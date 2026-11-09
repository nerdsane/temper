# Results of the permitted-follow-ons model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 16 | 17 | 3 | 0.0 | 4 hold | `a_revoked_member_takes_the_declared_path` |
| `--size=revocation` | 35 | 45 | 4 | 0.1 | 4 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `what_is_admitted_runs_its_follow_on_for_each_armer` | 1 | 16 |
| `revocation` | `a_refused_follow_on_leaves_no_record_stuck` | 3 | 70 |
| `revocation` | `no_follow_on_goes_through_with_no_permit` | 3 | 35 |
| `revocation` | `a_refused_path_is_journaled` | 3 | 35 |

4 rules taken out, 0 not as required.
