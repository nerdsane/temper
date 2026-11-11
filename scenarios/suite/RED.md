# The suite's reds (decision 189: a red the suite finds is a finding, and stays in the gate with its cause)

## a_reply_comes_only_from_a_current_holder, on the first tenant's first app (under triage, T1)

Found by the suite's multi-tenant storm at 522869136 (`work/dstp-B-suite-tenants`, ws-9, 11 November), seeds 2, 4, 5
and 7 of 0-7: the simulator's assertion library breaks `a_reply_comes_only_from_a_current_holder` on a counter of
tenant 1's app 1 (`t…01-a…01-Counter-r*`), each on a `start` its caller heard `Applied`. A scratch decode of seed 2
(never pushed): the actor's calls were `bump` (refused PolicyRefused), `bump` (NoSuchRecord), then `start`, answered
`Applied { position: 0 }`, and the library saw no release of it. Reading so far, not shown by a run: tenant 1's app 1 is
the simulator's own `RUN_APP` scope (crates/temper-sim/src/lib.rs:140), and an `Event::Released` names its actor by
`scenario_name` (the scope stripped, lib.rs:4955) while an `Event::Answered` names it as its caller did (the whole
scoped name), so the library's `let_go` (keyed by actor and request) would never match a reply to a caller that names
that scope's actor in full. If so the red is the harness's (crates/temper-sim, A1), not production's. Under triage by T1;
nothing in the storm was changed to step around it.

scenario=a_storm_holds_every_invariant seed=2 commit=52286913680d7fd8d66411a6b4ccc72a81ae9623 assertion=transition 877: a_reply_comes_only_from_a_current_holder is broken: a caller of t00000000000000000000000000000001-a00000000000000000000000000000001-Counter-r0 got a reply to "m\0\0\0\0\0\0\0\u{5}start\0\0\0\0\0\0\0\u{2}r0\0\0\0\0\0\0\0\u{1}\0\0\0\0\0\0\0\nfrom_count\u{1}\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\u{c}person-of-t1\u{1}\0\0\0\0\0\0\0\u{c}person-of-t1\0\0\0\0\0\0\0\0\u{8}storm-19\0\0\0\0\0\0\0\u{11}trace of storm-19\0\0\0\0\0\0\0\0", which no check let go from a current holder
scenario=a_storm_holds_every_invariant seed=4 commit=52286913680d7fd8d66411a6b4ccc72a81ae9623 assertion=transition 966: a_reply_comes_only_from_a_current_holder is broken: a caller of t00000000000000000000000000000001-a00000000000000000000000000000001-Counter-r4 got a reply to "m\0\0\0\0\0\0\0\u{5}start\0\0\0\0\0\0\0\u{2}r4\0\0\0\0\0\0\0\u{1}\0\0\0\0\0\0\0\nfrom_count\u{1}\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\u{c}person-of-t1\u{1}\0\0\0\0\0\0\0\u{c}person-of-t1\0\0\0\0\0\0\0\0\u{7}storm-6\0\0\0\0\0\0\0\u{10}trace of storm-6\0\0\0\0\0\0\0\0", which no check let go from a current holder
scenario=a_storm_holds_every_invariant seed=5 commit=52286913680d7fd8d66411a6b4ccc72a81ae9623 assertion=transition 316: a_reply_comes_only_from_a_current_holder is broken: a caller of t00000000000000000000000000000001-a00000000000000000000000000000001-Counter-r2 got a reply to "m\0\0\0\0\0\0\0\u{5}start\0\0\0\0\0\0\0\u{2}r2\0\0\0\0\0\0\0\u{1}\0\0\0\0\0\0\0\nfrom_count\u{1}\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\u{c}person-of-t1\u{1}\0\0\0\0\0\0\0\u{c}person-of-t1\0\0\0\0\0\0\0\0\u{7}storm-4\0\0\0\0\0\0\0\u{10}trace of storm-4\0\0\0\0\0\0\0\0", which no check let go from a current holder
scenario=a_storm_holds_every_invariant seed=7 commit=52286913680d7fd8d66411a6b4ccc72a81ae9623 assertion=transition 2133: a_reply_comes_only_from_a_current_holder is broken: a caller of t00000000000000000000000000000001-a00000000000000000000000000000001-Counter-r1 got a reply to "m\0\0\0\0\0\0\0\u{5}start\0\0\0\0\0\0\0\u{2}r1\0\0\0\0\0\0\0\u{1}\0\0\0\0\0\0\0\nfrom_count\u{1}\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\u{c}person-of-t1\u{1}\0\0\0\0\0\0\0\u{c}person-of-t1\0\0\0\0\0\0\0\0\u{8}storm-13\0\0\0\0\0\0\0\u{11}trace of storm-13\0\0\0\0\0\0\0\0", which no check let go from a current holder
