# Red before green: a timer armed on log schema 6 fires once upgraded

What `temper-v2 dst an_armed_timer_survives_an_upgrade --seed 0 --seeds 3` printed at c448f93a10 (arni/main at
7e3796e29c and this scenario, without the timers audit's preload fix 50da60b850), on the warm pool, 1 December 2026,
job v2-roles-from-records-20261201T141818Z-96355 (task t-v2-b6-roles-from-records, a Forum post). Seeds 0
to 2 all failed the same way, on the simulator's timers audit, before any read of the scenario's: the upgraded Clock's
status timer, due at 873364, is restorable, and the audit knew of no stored wake entry covering it, though the bucket
preloaded from the freeze holds that very entry (`wake/1970-01-01/00/14/...-Clock-due-1/1-1`), because the audit
learned of stored entries only from the PUTs it saw.

scenario=an_armed_timer_survives_an_upgrade seed=0 commit=c448f93a1033391aa82e2a3fbef9c12252d4b4d6 assertion=transition 10903: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Clock-due-1 has a restorable timer at 873364 and no stored entry covers it
scenario=an_armed_timer_survives_an_upgrade seed=1 commit=c448f93a1033391aa82e2a3fbef9c12252d4b4d6 assertion=transition 5214: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Clock-due-1 has a restorable timer at 873364 and no stored entry covers it
scenario=an_armed_timer_survives_an_upgrade seed=2 commit=c448f93a1033391aa82e2a3fbef9c12252d4b4d6 assertion=transition 5698: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Clock-due-1 has a restorable timer at 873364 and no stored entry covers it

## Again, with the freeze held to its due time

The red above no longer counts: the scenario's file changed after it, and now also fails a freeze made once its
Clock's timer was due (frozen at or after wound plus ten minutes), when nothing was armed. What `temper-v2 dst
an_armed_timer_survives_an_upgrade --seed 0 --seeds 3` printed at 41195edddc (arni/main at 7e3796e29c, this scenario with that
check, without the timers audit's preload fix 50da60b850), on the warm pool, 1 December 2026, job
v2-roles-from-records-20261201T193423Z-17409. The freeze passed the new check, and seeds 0 to 2 failed as above, on
the simulator's timers audit at the same transitions.

scenario=an_armed_timer_survives_an_upgrade seed=0 commit=41195edddc38ef4a7d3911b1bbea1a5786c19b2e assertion=transition 10903: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Clock-due-1 has a restorable timer at 873364 and no stored entry covers it
scenario=an_armed_timer_survives_an_upgrade seed=1 commit=41195edddc38ef4a7d3911b1bbea1a5786c19b2e assertion=transition 5214: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Clock-due-1 has a restorable timer at 873364 and no stored entry covers it
scenario=an_armed_timer_survives_an_upgrade seed=2 commit=41195edddc38ef4a7d3911b1bbea1a5786c19b2e assertion=transition 5698: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Clock-due-1 has a restorable timer at 873364 and no stored entry covers it
