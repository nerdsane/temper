# Known failing, by fact

These facts from the seam do not hold on the pinned runtime. Each scenario fails on every seed tried
(0 to 199, each run twice to one trace). `temper-scenarios --known-failing` lists them, `--list` leaves
them out, and `--run` runs them. None declares a covers line until someone with the authority rules on
it. This is news for the seam, and no scenario here papers over it.

## one_handler_at_a_time: "one handler at a time per actor"

`temper-scenarios --run one_handler_at_a_time --seed 0`

Node 1 stalls with a run open, and node 2 takes the actor over and opens a run: two runs on one actor,
each on its own copy of the database. On one node, one at a time does hold: the harness's audit checks
it at every handler start. The overlap follows from fencing at the reply.

## replaced_holder_work_stays_invisible: "a replaced holder's work never becomes visible"

`temper-scenarios --run replaced_holder_work_stays_invisible --seed 0`

Node 1 stalls and node 2 claims the actor, which moves the owner record to epoch 2. Node 1 wakes, takes
a write and commits it, and its file lands under epoch 1. Its caller hears "unknown". Node 2 dies before
storing anything, and node 3 restores the newest epoch with a first file, which is epoch 1. So write 3,
from a holder already replaced, is visible at epoch 3. Once a new holder has stored its first file
the old epoch is out of reach, so the window is from a claim to that first file.

## timer_give_up_is_recorded: "a give-up is recorded"

`temper-scenarios --run timer_give_up_is_recorded --seed 0`

A timer out of retries has its row deleted, and nothing else is written. The run that gave up rolled back
its own writes, the seam tells the machine nothing, and no row says it happened.
