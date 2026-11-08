# Red

That every run is replayed through the protocol, and a step the design does not allow fails it. Each scenario ran at the commit below, where `temper-sim` recorded each run's steps in the protocol's words and handed them to a judge that allowed everything and counted nothing. Each failed on its own assertion.

scenario=planted_step_fails_the_run seed=0 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=a second node takes an epoch already granted: seed 0 went uncaught
scenario=planted_step_fails_the_run seed=1 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=a second node takes an epoch already granted: seed 1 went uncaught
scenario=planted_step_fails_the_run seed=2 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=a second node takes an epoch already granted: seed 2 went uncaught
scenario=every_protocol_step_is_judged seed=0 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=over 8 seeds, never judged: every step the check lists
scenario=every_protocol_step_is_judged seed=1 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=over 8 seeds, never judged: every step the check lists
scenario=every_protocol_step_is_judged seed=2 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=over 8 seeds, never judged: every step the check lists
