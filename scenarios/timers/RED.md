# Red

Failure lines captured at commit `692cf86fc9255574a35acd86b9cd43831ca1adb8` (before the fix in
`vendor/temperd/crates/timers/src/core.rs`) on Tensorlake box `4cdd6z7ytoelqclnhb7n4`:

```
scenario=a_failed_first_wake_fires_within_one_scan seed=0 commit=692cf86fc9255574a35acd86b9cd43831ca1adb8 assertion=transition 2169: unloaded alarm Alarm-after-quiet whose first wake failed did not fire within one scan (75000 ms; WAKE_SCAN_EVERY=60000 ms)
scenario=a_failed_first_wake_fires_within_one_scan seed=1 commit=692cf86fc9255574a35acd86b9cd43831ca1adb8 assertion=transition 2262: unloaded alarm Alarm-after-quiet whose first wake failed did not fire within one scan (75000 ms; WAKE_SCAN_EVERY=60000 ms)
scenario=a_failed_first_wake_fires_within_one_scan seed=2 commit=692cf86fc9255574a35acd86b9cd43831ca1adb8 assertion=transition 2095: unloaded alarm Alarm-after-quiet whose first wake failed did not fire within one scan (75000 ms; WAKE_SCAN_EVERY=60000 ms)
```
