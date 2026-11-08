# Red

The facts the actor machine relies on from its host. Each scenario ran at the commit below, where the seam and the host were real and `temper-sim` was its surface with nothing behind it: no step ran, no fault fired and every trace hash was a constant. Each failed on its own assertion.

scenario=all_or_nothing seed=1 commit=ca4f9b6c9906632894d53b3db65b5ccc2b182b86 assertion=0 failures heard and 0 writes answered: nothing tested
scenario=answered_writes_are_in_every_later_restore seed=1 commit=ca4f9b6c9906632894d53b3db65b5ccc2b182b86 assertion=no write was answered: nothing tested
scenario=timer_is_delivered_while_set seed=1 commit=ca4f9b6c9906632894d53b3db65b5ccc2b182b86 assertion=only [] had a timer's setting answered: nothing tested
scenario=lost_node_actors_are_taken_over seed=1 commit=ca4f9b6c9906632894d53b3db65b5ccc2b182b86 assertion=the timer's setting was never answered: nothing tested
scenario=one_handler_at_a_time seed=1 commit=ca4f9b6c9906632894d53b3db65b5ccc2b182b86 assertion=no handler started
scenario=replaced_holder_work_stays_invisible seed=1 commit=ca4f9b6c9906632894d53b3db65b5ccc2b182b86 assertion=the stalled holder committed nothing after it was replaced: nothing tested
scenario=timer_give_up_is_recorded seed=1 commit=ca4f9b6c9906632894d53b3db65b5ccc2b182b86 assertion=the timer never gave up: nothing tested
