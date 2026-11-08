# Known failing, by fact

These facts from the seam do not hold on the pinned runtime. Each scenario fails on every seed tried,
each seed run twice to one trace. `temper-scenarios --known-failing` lists them, `--list` leaves them
out, and `--run` runs them. Neither declares a covers line until someone with the authority rules on it.
This is news for the seam, and no scenario here papers over it.

## timer_give_up_is_recorded: "a give-up is recorded"

`temper-scenarios --run timer_give_up_is_recorded --seed 0`

A timer out of retries has its row deleted, and nothing else is written. The run that gave up rolled back
its own writes, the seam tells the machine nothing, and no row says it happened.

## barrier_can_tell_a_node_can_no_longer_reply: "a way to tell that every node has adopted a change or can no longer reply for that app's actors"

`temper-scenarios --run barrier_can_tell_a_node_can_no_longer_reply --seed 0`

The pinned runtime offers no such signal. The nearest thing a barrier could read is a node's lease, and
that cannot tell it: node 1 stalls until its lease has run out on every other clock, no one claims its
actor, it wakes, and it answers a write, because its ownership check still passes.

## Not run

"The node transport keeps mutual TLS, timeouts, caps and a versioned protocol" has no scenario. The
simulator replaces the transport, so a scenario here cannot reach any of it. It needs a check on the
real transport, by another route.
