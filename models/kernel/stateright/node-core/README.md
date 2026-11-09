# The node-core model

Decision 125: DST runs the production node core, with only its drivers' I/O simulated. This is the small model of that
core's stepping, written before the core exists: what a node's core is told, one input at a time, and what it says to do
next, for one actor on two nodes under leases, takeover, timers and delivery. It is checked to stated sizes and proves
nothing for any size.

## What it is

Each node has a core: the actor's lease as the core believes it, its stage (unloaded, loading, ready, running, committing),
its instance and the database version that instance's memory mirrors, which opening of the database its runs use, its
mailbox, the run out and the Ok replies it holds. Beside the core is the node's disk, whose database outlives the process.
What a core asks for is out with a driver until its result comes back, and results come back in any order:

- a load: an install from the bucket at takeover, or a rebuild from the node's own database, with the hook's build;
- a run's future, for a message or the actor's one timer, which ends ok or failed;
- its commit, a disk job, which lands or fails;
- its ownership check and upload, a write to the bucket, which the bucket applies (passing or not) and whose answer then
  comes back.

Time moves. A holder renews its lease while it lasts; the core's own lease timer fences the actor once it has run out. A
process takes the actor when its lease is free, under the next epoch. A process crashes, losing everything but its disk
and a check already in the network, and boots again under a new boot. Callers send a message to either node, and send it
again only when it was refused, which means it never reached a handler. `props.rs` reads the bucket's history (what each
passing check made durable), the replies, what is out, and what each run started from.

## Rules and what fails without each

| Rule | SPEC | Code it stands for, once the core exists | What fails without it |
|---|---|---|---|
| `one_run_at_a_time` | S-LOG-06 | the engine's stage, and the core's one instance per actor | `at_most_one_live_run_on_a_node` |
| `a_failed_run_is_rebuilt` | S-LOG-06 | `RunResult::Err` and `CommitFailed` give no instance back; `Stage::Rebuilding` | `a_run_starts_from_its_database` |
| `an_old_run_s_result_changes_nothing` | S-LOG-06 | `work_owner(work) == Some(actor)` before an instance goes back (`about_to_report`) | `a_run_starts_from_its_database` |
| `a_closed_database_takes_no_commit` | S-LOG-06 | a fence closes the slot (`CloseDb`), so `run::save` of an old run fails | `a_run_starts_from_its_database` |
| `reply_waits_for_the_check` | S-LOG-06, S-COMMIT-01 | `Output::Held` and `Effect::Release` | `every_ok_reply_is_durable` |
| `the_check_names_its_epoch` | S-LOG-06 | ownership's conditional write of the owner record | `no_durable_commit_is_lost` |
| `checks_land_in_commit_order` | S-LOG-06 | storage's uploads of one actor, one at a time, in order | `no_durable_commit_is_lost` |
| `serve_only_within_the_lease` | S-LOG-06 | ownership's lapse, and the fence it makes | `at_most_one_node_serves` |
| `take_only_a_lapsed_lease` | S-LOG-06 | ownership's acquire | `at_most_one_node_serves` |
| `a_fence_refuses_only_what_never_ran` | S-LOG-06, S-CLUSTER-03 | `RefuseReason::Fenced` for the mailbox, `Outcome::Unknown` for a run or a held reply | `each_message_takes_effect_at_most_once` |
| `a_firing_consumes_its_arming_in_its_commit` | S-WORK-02 | `run::begin_firing` and the firing's commit | `each_arming_takes_effect_at_most_once` |
| `fire_only_when_due` | S-WORK-02 | `run::begin_firing`'s `now_ms` | `no_timer_fires_before_its_time` |

`at_rest_every_send_is_answered` holds that with nothing left to do, every send has had its one reply, so nothing is
lost between a core and its drivers. The witnesses say the sizes reach an Ok reply, a takeover that serves, a message
refused at a fence and answered Ok when sent again, a failed run rebuilt and a later one made durable, a check of a lost
lease ending its reply unknown, the timer made durable, and a node serving again after a crash. The rules are the
author's own; no plant agent has tried this model.

## What it leaves out

- A frame that arrives twice: temperd runs it twice, and v2's machine dedups above it, which `messages` holds.
- Clock skew between nodes: a lease is read the same on both. The seam's skew is the kernel models' and DST's.
- More than one actor: the core keeps each actor's runs apart, and nothing here crosses actors.
- How a disk job or a future overlaps another on real threads: each result here comes back whole, as the simulated
  driver gives it, and storage's locks are what hold between them.
- Liveness under fairness: `at_rest_every_send_is_answered` is the only progress it states.

## How the code is tied

Not yet: the core it models is piece 2 of `work/build/run/unit-notes/one-executor.md` in the records. Once `Core<A>`
exists, a tie crate beside `models/board-tie` takes seeded walks of this model's steps and asks each of the real `Core`
on the simulated driver: a load, a run's start and end, a commit's landing or failure, a check's answer, a lapse and a
crash. At each step the two must agree on the stage, whether an instance is in hand and from which version, what is
out, and what each caller heard. Until then, nothing holds the program to these rules.

## Runs

```sh
../run.sh node-core check
../run.sh node-core check --size=two-messages
../run.sh node-core check --size=three-epochs
../run.sh node-core races
```
