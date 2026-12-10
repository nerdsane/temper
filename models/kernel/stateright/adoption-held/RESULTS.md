# adoption-held: what ran

This run predates t-v2-adoption-model-per-app-look (30 November), which took out the sixth fix,
`the_swap_waits_on_no_look_at_the_older_life`, and its property `no_look_holds_a_swap`: since main 6e8dc77158 a look waits
on no ask or swap. Its counts are of the model before that.

At `8be83d74cf` (branch `v2-host/adopt-fix`), on warm-9, job `v2-kernel-1795861737-39518` (submit log
`v2-kernel-20261128T102852Z-39509`), `--threads=8`. Each size is a complete search (BFS, exhaustive).

| Size | At main (`--set AT_MAIN=1`) | Held (the six fixes in) |
|---|---|---|
| `default` (MEMBERS 1, DEPLOYS 1, ASKS 1, REQUESTS 1, FAULTS 1, LISTING_FAULTS 1, STOPS 1, HANDLERS 1) | 8,578 states; FAILS `no_answer_while_an_older_life_can_write`, `every_deploy_this_life_heard_of_is_adopted`, `every_asked_deploy_is_answered` | 22,425 states; all 6 hold |
| `restart` (RESTARTS 1, ASKS 2, no faults) | 2,911; FAILS both liveness properties | 2,821; all 6 hold |
| `polls` (ASKS 3, no faults) | 6,186; FAILS both liveness properties | 7,933; all 6 hold |
| `two-deploys` (DEPLOYS 2, ASKS 2, FAULTS 1) | 25,629; FAILS both liveness properties | 27,595; all 6 hold, every witness reached |
| `fresh` (OLDER_LIFE 0) | 3,602; FAILS both liveness properties | 3,423; all 6 hold |

`default` without `a_look_loads_what_is_still_named` (each actor loaded once, the code at `58567a360c`): 16,085 states,
FAILS `every_asked_deploy_is_answered`: a load turned away leaves the actor `Older` with nothing pending, and no look loads
it again.

The counts are lower than at `40127bf9c0` because an actor an older life names now starts only on a load the node handed out
(`Starts` needs one pending), and a load can be turned away (`Work(NeverRan)` on a `Load`). For the same reason
`an_answer_waits_for_an_actor_still_starting` is not reached at `default`: its one ask comes while the node is behind, before
any look has loaded an actor. It is reached at `polls` and `two-deploys`. `at_rest` is now read once a second has passed,
with a step that only arms the next retry or look counting as no change, so a node that looks each second and loads nothing
is at rest; before, the look's one-second cycle kept such a node from ever resting, and the once-only load held.

At every size `nothing_is_adopted_past_the_journal`, `the_row_never_moves_back` and `no_answer_while_an_old_handler_is_open`
hold at main too: what the code adopts is always in the journal and in its order; what goes wrong is that it stops.

RACES
