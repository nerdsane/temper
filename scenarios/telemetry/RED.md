# Red before green: each committed move told once as a typed view

Each line is what `temper-v2 dst moves_are_told_once_as_typed_views --seed N` printed on the red commit (20adaa828e), where no node tells a
committed move as a view yet. Run on box 1jtwjsqz5iffft4ugf5uz (Tensorlake, 16 CPUs), 24 November 2026, seeds 0, 1 and 2.

## Each committed move told once as a typed view (S-DOOR-09)

scenario=moves_are_told_once_as_typed_views seed=0 commit=20adaa828e96677fc09884961f1018f455e6c0aa assertion=transition 41145: no node said a move line: 3 lines said in all, none a typed view of a committed move
scenario=moves_are_told_once_as_typed_views seed=1 commit=20adaa828e96677fc09884961f1018f455e6c0aa assertion=transition 21948: no node said a move line: 2 lines said in all, none a typed view of a committed move
scenario=moves_are_told_once_as_typed_views seed=2 commit=20adaa828e96677fc09884961f1018f455e6c0aa assertion=transition 23736: no node said a move line: 4 lines said in all, none a typed view of a committed move

## Checks red as their rows say

### 44-secret-type
At main the check didn't build, so main's 77 telemetry and log-writer findings went unseen. Release 2 builds it and prints them, on paths release 2 doesn't change. v2-observability's 44 cleanup turns it green (hub a Forum post).
```text
secret-type: crates/temper-admission/src/bin/temper_admission.rs names Span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/bin/temper_admission.rs names span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/gate.rs names Span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/gate.rs names span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/modules.rs names _span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/modules.rs names span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/rules.rs names span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/solvers.rs names span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/solvers.rs names telemetry: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/store.rs names _span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-admission/src/vacuity.rs names span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-host/src/told.rs names say: only an entry program under src/bin answers with a line, and a log line goes through the log writer
secret-type: crates/temper-io/src/telemetry.rs names SPANS_A_REQUEST: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-io/src/telemetry.rs names Span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-io/src/telemetry.rs names span: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-io/src/telemetry.rs names span_json: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-io/src/telemetry.rs names spans: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
secret-type: crates/temper-io/src/telemetry.rs names stderr: a log line goes through the log writer, as a typed view
secret-type: crates/temper-io/src/telemetry.rs says it exports by its name: a telemetry export goes through the telemetry writer, which takes a typed view, and a production exporter that does is named in this check
```

### 49-one-timer-kind
main's list out of date since 964f8b601e (seam_row); release 2 prints 7 of main's own 10 lines, none new (hub YES a Forum post). t-v2-one-timer-kind-list-stale turns it green.
```text
one-timer-kind: crates/temper-kernel/src/commit.rs:3145: `txn.cancel_timer(timer.as_str())?;` calls temper_kernel::Txn::cancel_timer: only a move's commit arms, cancels or replaces a timer, so put it in the commit's follow-ons
one-timer-kind: crates/temper-kernel/src/commit.rs:4267: `Some(deadline_ms) => txn.set_timer(WAKE_TIMER, deadline_ms, &[], fire_retries()),` calls temper_kernel::Txn::set_timer: only a move's commit arms, cancels or replaces a timer, so put it in the commit's follow-ons
one-timer-kind: crates/temper-kernel/src/commit.rs:4268: `None => txn.cancel_timer(WAKE_TIMER),` calls temper_kernel::Txn::cancel_timer: only a move's commit arms, cancels or replaces a timer, so put it in the commit's follow-ons
one-timer-kind: crates/temper-kernel/src/commit.rs:4640: `return txn.set_timer(&timer.name, deadline_ms, &timer.payload, fire_retries());` calls temper_kernel::Txn::set_timer: only a move's commit arms, cancels or replaces a timer, so put it in the commit's follow-ons
one-timer-kind: no call reads `TimerChange::Cancel { timer } => txn.cancel_timer(timer.as_str())?,`, so nothing here says how a commit reaches the seam's timers
one-timer-kind: no call reads `return txn.set_timer(armed.name.as_str(), deadline_ms, &timer.payload, fire_retries());`, so nothing here says how a commit reaches the seam's timers
one-timer-kind: no call reads `txn.set_timer(WAKE_TIMER, *deadline_ms, &[], fire_retries())?;`, so nothing here says how a commit reaches the seam's timers
```

### 50-ledger
Release 2's four S-LOG-10 plants are caught by 49-actor-at-its-cap, whose route is not S-LOG-10's, proven. S-LOG-10's row in promises/held.txt:46 holds it: nothing compacts on a production node yet, so the proven route has no production code to name (hub for Rita, 30 Nov, no route change). Task t-v2-log-10-scenario brings S-LOG-10's scenario on its own route and turns these four lines green. The other three lines (S-CLUSTER-03 and S-WORK-01 twice) are main's own, printed at 938801ef71 too, and none are new.
```text
ledger-check: plants/S-CLUSTER-03/a-live-door-tells-a-late-answer-unknown: its check "a_start_waits_for_its_apps_grants" does not cover S-CLUSTER-03 by its route, dst
ledger-check: plants/S-LOG-10/a-checkpoint-trims-after-its-commit: its check "49-actor-at-its-cap" does not cover S-LOG-10 by its route, proven
ledger-check: plants/S-LOG-10/a-release-2-that-writes-no-checkpoint: its check "49-actor-at-its-cap" does not cover S-LOG-10 by its route, proven
ledger-check: plants/S-LOG-10/timer-rows-before-the-trim: its check "49-actor-at-its-cap" does not cover S-LOG-10 by its route, proven
ledger-check: plants/S-LOG-10/timer-rows-never-written: its check "49-actor-at-its-cap" does not cover S-LOG-10 by its route, proven
ledger-check: plants/S-WORK-01/a-record-s-arming-leaves-the-old-one: its check "49-one-log-schema" does not cover S-WORK-01 by its route, structure
ledger-check: plants/S-WORK-01/armings-keyed-by-timer-name-alone: its check "each_record_s_timer_fires_beside_its_siblings" does not cover S-WORK-01 by its route, structure
```

### 60-no-phase-without-faults
The three siblings lines main printed here are gone since t-v2-siblings-phases-have-faults: scenarios/timers/siblings.rs arms and fires its bells under the seed's faults (`Sim::run_for`), with no drive or pass, and its one quiet tail after them has a reasoned row in checks/dst-guards/fault-free.txt (S-WORK-01, armed bells toll once faults end; focus's ruling, a Forum post). 60 is still red on main's own lines. With main at 549e2d90cc merged, 60 read every phase ("fault-free phases: 97 rows, 0 owed from 40cbc331a, 100 sites") and reached its guard's canaries, where it printed the second line below: guard-canaries/fault-free/a-schedule-starts-with-its-faults-held.patch expects the guard's message as it was before 5612f48dda added `start_under_small_caps` to the starts that may hold a run's faults, and the guard now names four starts where the canary names three (warm job v2-kernel-dst-burndown-20261201T024831Z-62889). With main at b5b8c5ccd8 merged, 60 stops before it reads any phase, on the first line below: scenarios/status/fresh_life.rs (b3eb8cce18) takes `Run::start_set_up_before_the_faults` with no entry in the guard's HELD_ENDS (warm job v2-kernel-dst-burndown-20261201T032506Z-13557).
```text
suite: decision 207: start_set_up_before_the_faults is named once, at scenarios/app_scope/mod.rs a_pass_acts_only_in_its_app, …
canary a-schedule-starts-with-its-faults-held.patch: MISSED, the guard exited 1 without its message: only scenarios/suite/storm.rs start_for_the_storm, scenarios/suite/storm.rs start_set_up_before_the_faults, scenarios/suite/storm.rs start_upgraded may hold a run's faults until it begins them (decision 207): scenarios/suite/storm.rs start_held faults-held
```
