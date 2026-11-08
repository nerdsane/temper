# Red

The facts the actor machine relies on from its host. Each scenario ran at the commit below, where the seam and the host were real and `temper-sim` was its surface with nothing behind it: no step ran, no fault fired and every trace hash was a constant. Each failed on its own assertion.

scenario=all_or_nothing seed=1 commit=3b9f63e64bbf767c26f98729461b9dacfbf2c993 assertion=0 failures heard and 0 writes answered: nothing tested
scenario=answered_writes_are_in_every_later_restore seed=1 commit=3b9f63e64bbf767c26f98729461b9dacfbf2c993 assertion=no write was answered: nothing tested
scenario=timer_is_delivered_while_set seed=1 commit=3b9f63e64bbf767c26f98729461b9dacfbf2c993 assertion=only [] had a timer's setting answered: nothing tested
scenario=lost_node_actors_are_taken_over seed=1 commit=3b9f63e64bbf767c26f98729461b9dacfbf2c993 assertion=the timer's setting was never answered: nothing tested
scenario=one_handler_at_a_time seed=1 commit=3b9f63e64bbf767c26f98729461b9dacfbf2c993 assertion=no handler started
scenario=replaced_holder_work_stays_invisible seed=1 commit=3b9f63e64bbf767c26f98729461b9dacfbf2c993 assertion=the stalled holder committed nothing after it was replaced: nothing tested
scenario=timer_give_up_is_recorded seed=1 commit=3b9f63e64bbf767c26f98729461b9dacfbf2c993 assertion=the timer never gave up: nothing tested
