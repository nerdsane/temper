# adoption-tie: what ran

## Option B: the older life is a fence, not a look (t-v2-evolve-never-scans-actors)

On warm-2, job `v2-evolve-B-ties-1796096640-18246` (submit log `v2-evolve-B-ties-20261201T033117Z-18232`, exit 0), at
scratch commit 923ddc94d3: the code at v2-evolve-B-code 6c7142745f, where `Pointers` waits once per life on its clock and
looks at no actor. The walk as checks/79 runs it, its row's three rules each checked against the model's own `rules`:

```
adoption-tie: pass-listing: 1 listings in 20 turns over 1000 ms, its listing never whole
adoption-tie: two-apps: app Y answered on turn 1 of 200 while app X's every pointer ask failed
adoption-tie: the held model, 400 walks at each of 5 sizes, agrees with the code on each of 42198 steps
adoption-tie: without a_turn_takes_off_only_the_rows_it_read, shortest:
  default seed 50: Work(Done): the board (pointer, barrier, wants, counts): the model's (None, None, None, false), the code's (None, None, Some(2), false)
adoption-tie: without a_node_behind_takes_its_turn_on_an_empty_board, shortest:
  default seed 267: Turn { listing_fails: false }: the model's turn has [] left, and the code's is turning true
adoption-tie: without the_answer_waits_for_the_drain, shortest:
  fresh seed 106: Turn { listing_fails: false }: what the node keeps: the model's Kept { adopted: Some(2), wants: Some(2), passed: Some(2), drain_unread: true }, the code's Kept { adopted: Some(2), wants: Some(2), passed: Some(1), drain_unread: true }
```

The model is walked with `the_answer_waits_for_the_older_life` out, the code's wait over at each life's start, and the
model's loads its own (README). In the same job, with `&& older_life_ended` made `&& true` in `give_the_answer`, this walk
still exits 0, as it should: the older life is board-row-tie's, which exits 1 there.

The look's rules, `the_older_life_is_looked_at_again_each_turn`, `a_failed_listing_settles_nothing` and
`a_look_loads_what_is_still_named`, left walks.txt with the look, and `long-look` and `stalls` left the tie. What follows is
what they found while the code looked.

At `8be83d74cf` (branch `v2-host/adopt-fix`, the code with every fix), on warm-9, job `v2-kernel-1795861737-39518` (submit
log `v2-kernel-20261128T102852Z-39509`). The reds ran in the same job on scratch branches that put this tie and model, and
the limit they name, on older code: `e554c3937d` (the code at `2f70f8ad1e`) and `6dd4fbf68f` (the code at `58567a360c`).

## Round 3: `pass-listing`, and `long-look` at 32 reads a turn

At `2a4fb1bfb5` (branch `v2-host/adopt-fix-land`, `OLDER_LIFE_READS_PER_TURN` 32), job `v2-kernel-1795864859-81057` (submit
log `v2-kernel-20261128T112045Z-80792`); the red at `dde30349ec`, this tie on the code before round 3, in the same job.

```
2a4fb1bfb5: adoption-tie: long-look: 96 actors, 32 store reads in the turn a deploy was told during, its ask on the next turn, every actor loaded in 6 turns of at most 32 reads each
2a4fb1bfb5: adoption-tie: pass-listing: 1 listings in 20 turns over 1000 ms, its listing never whole
dde30349ec: adoption-tie: pass-listing RED in the code: 20 listings in 20 turns over 1000 ms, its listing never whole
2a4fb1bfb5: adoption-tie: the held model, 400 walks at each of 5 sizes, agrees with the code on each of 46196 steps
```

## `long-look`: green at the head, red before it

```
8be83d74cf: adoption-tie: long-look: 192 actors, 64 store reads in the turn a deploy was told during, its ask on the next turn, every actor loaded in 6 turns of at most 64 reads each
e554c3937d (2f70f8ad1e's code): adoption-tie: long-look RED in the code: the turn a deploy was told during made 193 store reads for the older life, and its swap waited on each; at most 64
6dd4fbf68f (58567a360c's code): the same, 193 reads
```

Before the bound, the first look read the listing and every one of the 192 actors in the one turn, and the deploy told
during it waited for all of them: on a production node, 24,000 actors and 6 minutes. At the head a turn reads at most
`OLDER_LIFE_READS_PER_TURN` (64), the next turn goes on from where it stopped, and a turn that asks for or moves a pointer
reads none.

## `walk` (check 79's row): exit 0

The held model, 400 walks at each of 5 sizes, agrees with the code on each of 46,196 steps, and each of the 8 rules taken
out is found apart; `a_look_loads_what_is_still_named` at `polls seed 308`, where the code loads an actor again and the model
without the rule does not. At `6dd4fbf68f` (58567a360c's code, which loaded each actor once) the walks differ from the held
model, and without that rule they agree with the code: the code then was the model without it.

## `stalls`: exit 0

Every property's shortest counterexample in the model at main (6 to 11 steps at `default`, `restart` and `two-deploys`),
and each fix's own (`held but for`), replayed through the held model and the code: every step agreed, and the code gets
there. `a_look_loads_what_is_still_named`'s own: `every_asked_deploy_is_answered` fails in 10 steps (1,120 states) when a load
is turned away and the next look does not load again.
