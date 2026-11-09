# Results of the upload model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 6,034 | 19,965 | 11 | 0.1 | 8 hold, FAILS: `x_a_committed_uploads_bytes_are_never_swept` | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `a_commit_names_only_bytes_the_store_has` | 5 | 1,200 |
| `default` | `a_commit_names_only_bytes_the_store_has` | 3 | 264 |
| `default` | `named_bytes_stay_readable` | 4 | 446 |
| `default` | `what_stands_under_a_name_has_a_commit` | 2 | 61 |
| `default` | `at_most_one_sweep_a_window` | 7 | 4,344 |
| `default` | `bytes_no_commit_names_are_never_read` | 2 | 65 |
| `default` | `a_committed_upload_can_be_read` | 2 | 47 |
| `default` | `one_key_names_one_thing` | 4 | 388 |

8 rules taken out, 0 not as required.
