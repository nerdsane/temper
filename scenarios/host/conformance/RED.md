# Red

Every scenario here failed on its own assertion at commit `ad55579847d5`, where the seam and the host were real and `temper-sim` was its surface with nothing behind it: no steps ran, no fault fired and the trace hash was a constant.

| Scenario | Seed | Assertion |
| --- | --- | --- |
| one_handler_at_a_time | 1 | no handler started |
| all_or_nothing | 1 | 0 failures heard and 0 writes answered: nothing tested |
| answered_writes_are_in_every_later_restore | 1 | no write was answered: nothing tested |
| replaced_holder_work_stays_invisible | 1 | the stalled holder committed nothing after it was replaced: nothing tested |
| timer_is_delivered_while_set | 1 | no timer's setting was answered: nothing tested |
| timer_give_up_is_recorded | 1 | the timer never gave up: nothing tested |
| lost_node_actors_are_taken_over | 1 | the timer's setting was never answered: nothing tested |
