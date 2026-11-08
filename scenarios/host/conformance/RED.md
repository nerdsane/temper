# Red

The facts the actor machine relies on from its host. Each scenario ran at the commit below, where the seam and the host were real and `temper-sim` was its surface with nothing behind it: no step ran, no fault fired and every trace hash was a constant. Each failed on its own assertion.

scenario=one_handler_at_a_time_per_node seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no handler started
scenario=replaced_holder_reply_and_sends_never_leave seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the new holder never answered: nothing tested
scenario=replaced_holder_late_write_may_return seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no restore came after a replaced holder's commit: nothing tested
scenario=all_or_nothing seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=0 failures heard and 0 writes answered: nothing tested
scenario=answered_writes_are_in_every_later_restore seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no write was answered: nothing tested
scenario=restore_after_first_snapshot_excludes_replaced_work seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no restore came after a replaced holder's commit: nothing tested
scenario=timer_is_delivered_while_set seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=only [] had a timer's setting answered: nothing tested
scenario=lost_node_actors_are_taken_over seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the timer's setting was never answered: nothing tested
scenario=timer_give_up_is_recorded seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the timer never gave up: nothing tested
scenario=barrier_can_tell_a_node_can_no_longer_reply seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the first write was never answered: nothing tested
