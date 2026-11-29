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
