# Red

Failure lines captured at commit `692cf86fc9255574a35acd86b9cd43831ca1adb8` (before the fix in
`vendor/temperd/crates/timers/src/core.rs`) on Tensorlake box `4cdd6z7ytoelqclnhb7n4`:

```
scenario=a_failed_first_wake_fires_within_one_scan seed=0 commit=692cf86fc9255574a35acd86b9cd43831ca1adb8 assertion=transition 2169: unloaded alarm Alarm-after-quiet whose first wake failed did not fire within one scan (75000 ms; WAKE_SCAN_EVERY=60000 ms)
scenario=a_failed_first_wake_fires_within_one_scan seed=1 commit=692cf86fc9255574a35acd86b9cd43831ca1adb8 assertion=transition 2262: unloaded alarm Alarm-after-quiet whose first wake failed did not fire within one scan (75000 ms; WAKE_SCAN_EVERY=60000 ms)
scenario=a_failed_first_wake_fires_within_one_scan seed=2 commit=692cf86fc9255574a35acd86b9cd43831ca1adb8 assertion=transition 2095: unloaded alarm Alarm-after-quiet whose first wake failed did not fire within one scan (75000 ms; WAKE_SCAN_EVERY=60000 ms)
```

Failure lines of `each_record_s_timer_fires_beside_its_siblings` (S-WORK-01) captured at commit
`59526bf85954c409e728dcac64825df6628500e4`, before the kernel keeps armings by record, on warm box warm job
`v2-sim-anywhere-3-1795797504-79251` (27 Nov 2026, 16:38Z), seeds 0-7:

```
scenario=each_record_s_timer_fires_beside_its_siblings seed=0 commit=59526bf85954c409e728dcac64825df6628500e4 assertion=transition 725: four bells of tower t each armed toll, in the order ["t.a", "t.b", "t.c", "t.d"], and 120s after the last the tolls that fired were ["t.d"]: S-WORK-01, a timer fires on the record that armed it, beside a sibling's of the same name
scenario=each_record_s_timer_fires_beside_its_siblings seed=1 commit=59526bf85954c409e728dcac64825df6628500e4 assertion=transition 673: four bells of tower t each armed toll, in the order ["t.a", "t.b", "t.c", "t.d"], and 120s after the last the tolls that fired were ["t.d"]: S-WORK-01, a timer fires on the record that armed it, beside a sibling's of the same name
scenario=each_record_s_timer_fires_beside_its_siblings seed=2 commit=59526bf85954c409e728dcac64825df6628500e4 assertion=transition 607: four bells of tower t each armed toll, in the order ["t.a", "t.b", "t.c", "t.d"], and 120s after the last the tolls that fired were ["t.d"]: S-WORK-01, a timer fires on the record that armed it, beside a sibling's of the same name
scenario=each_record_s_timer_fires_beside_its_siblings seed=3 commit=59526bf85954c409e728dcac64825df6628500e4 assertion=transition 683: four bells of tower t each armed toll, in the order ["t.a", "t.b", "t.c", "t.d"], and 120s after the last the tolls that fired were ["t.d"]: S-WORK-01, a timer fires on the record that armed it, beside a sibling's of the same name
scenario=each_record_s_timer_fires_beside_its_siblings seed=4 commit=59526bf85954c409e728dcac64825df6628500e4 assertion=transition 1510: four bells of tower t each armed toll, in the order ["t.a", "t.b", "t.c", "t.d"], and 120s after the last the tolls that fired were ["t.d"]: S-WORK-01, a timer fires on the record that armed it, beside a sibling's of the same name
scenario=each_record_s_timer_fires_beside_its_siblings seed=5 commit=59526bf85954c409e728dcac64825df6628500e4 assertion=transition 783: four bells of tower t each armed toll, in the order ["t.a", "t.b", "t.c", "t.d"], and 120s after the last the tolls that fired were ["t.d"]: S-WORK-01, a timer fires on the record that armed it, beside a sibling's of the same name
scenario=each_record_s_timer_fires_beside_its_siblings seed=6 commit=59526bf85954c409e728dcac64825df6628500e4 assertion=transition 687: four bells of tower t each armed toll, in the order ["t.a", "t.b", "t.c", "t.d"], and 120s after the last the tolls that fired were ["t.d"]: S-WORK-01, a timer fires on the record that armed it, beside a sibling's of the same name
scenario=each_record_s_timer_fires_beside_its_siblings seed=7 commit=59526bf85954c409e728dcac64825df6628500e4 assertion=transition 677: four bells of tower t each armed toll, in the order ["t.a", "t.b", "t.c", "t.d"], and 120s after the last the tolls that fired were ["t.d"]: S-WORK-01, a timer fires on the record that armed it, beside a sibling's of the same name
```
