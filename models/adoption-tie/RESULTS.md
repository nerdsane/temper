# adoption-tie: what ran

At `40127bf9c0` (branch `v2-host/adoption-model`, from main `2a48059b22`, whose `temper-host` it builds), on warm-12, job
`v2-models-proofs-1795856649-86072` (submit log `v2-models-proofs-20261128T090113Z-85952`).

## `walk the_answer_waits_for_the_older_life the_answer_waits_for_the_drain`: exit 0

```
adoption-tie: at main (the fixes out of the model), 400 walks at each of 5 sizes agree with the code on each of 31669 steps
adoption-tie: with the_older_life_is_looked_at_again_each_turn in the model, the code differs (the code lacks it), shortest:
  fresh seed 110: Turn { listing_fails: false }: what the node keeps: the model's Kept { adopted: Some(2), wants: Some(2), passed: Some(2), drain_unread: false, settled: true }, the code's Kept { adopted: Some(2), wants: Some(2), passed: None, drain_unread: false, settled: false }
adoption-tie: with a_turn_takes_off_only_the_rows_it_read in the model, the code differs (the code lacks it), shortest:
  restart seed 30: Work(Done): the board (pointer, barrier, wants, counts): the model's (None, None, Some(2), false), the code's (None, None, None, false)
  after [Request, Turn { listing_fails: false }, Deploy, Work(Done)]
adoption-tie: with a_failed_listing_settles_nothing in the model, the code differs (the code lacks it), shortest:
  default seed 118: Turn { listing_fails: true }: ... the model's ... settled: false }, the code's ... settled: true }
  after [AskAnswer, Turn { listing_fails: true }]
adoption-tie: with a_node_behind_takes_its_turn_on_an_empty_board in the model, the code differs (the code lacks it), shortest:
  two-deploys seed 370: Turn { listing_fails: false }: the model's turn has [Ask { wanted: Some(2) }] left, and the code's is turning false
  after [Starts(1), Deploy, Turn { listing_fails: false }, Work(Done), Stores(1), Work(NeverRan), Turn { listing_fails: false }, Tick, Turn { listing_fails: false }]
adoption-tie: without the_answer_waits_for_the_older_life, shortest: fresh seed 110: ...
adoption-tie: without the_answer_waits_for_the_drain, shortest: two-deploys seed 376: ...
```

So the model at main is the code on every walked step, the code lacks each of the four fixes, and it holds the two guards
it has.

## `stalls`: exit 1, every counterexample red in the code

Each is the model's shortest at main, replayed through `PointerTurns` with every step agreeing, then 200 more turns of the
code alone, a second apart, every ask answered:

| Stall | Size, steps | The schedule | The code after 200 more turns |
|---|---|---|---|
| The known one: the older life is looked at once | `restart`, 10, no faults | `AskAnswer, Starts(1), Turn, Work x3, Turn, Work x2, Stores(1)`: the member is starting when the Counts turn looks | pointer `Some(1)`, barrier `None`, `settled: false`, 0 asks; the answer asked for `Some(1)` never comes |
| A turn takes off a newer Wants row | `restart`, 10, no faults | `Request, Turn, Work x2, Turn, Work, Deploy, Work, Starts(1), Stores(1)`: the Deploy's Wants lands between the turn's read and its `Remove` | pointer `Some(1)`, wants `None`, 0 asks; told `Some(2)`, head 2 |
| A failed first ask on an empty board | `default`, 8 | `Deploy, Turn, Work, Work(NeverRan), Turn, Tick, Starts(1), Stores(1)` | pointer `None`, node wants `Some(2)`, 0 asks in 200 turns |
| A failed listing settles the older life | `default`, 6 | `Deploy, Turn, Work x2, AskAnswer, Turn { listing_fails: true }` | barrier passes `Some(2)` with the member `Older`, never stored this life |

`every_asked_deploy_is_answered` at `default` and `two-deploys` is shortest through the empty-board stall (9 steps).
`no_answer_while_an_old_handler_is_open` holds at main at all three sizes.

The `held but for` lines replay the held model with one fix out. Three of the four differ from the code at an earlier
step, as they must: the held model keeps the other fixes and the code has none. The fourth (the empty board) agrees and is
red, as above.
