# Results of the erasure model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 37 | 101 | 8 | 0.0 | 4 hold | `an_answer_comes_with_a_node_lost` |
| `--size=loss` | 115 | 327 | 9 | 0.0 | 4 hold | none |
| `--size=restore` | 43 | 84 | 8 | 0.0 | 4 hold | `an_answer_comes_with_a_node_lost` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `no_reply_holds_the_value_after_the_answer` | 7 | 48 |
| `default` | `no_reply_holds_the_value_after_the_answer` | 8 | 61 |
| `loss` | `no_reply_holds_the_value_after_the_answer` | 8 | 117 |
| `default` | `no_reply_holds_the_value_after_the_answer` | 7 | 46 |
| `default` | `the_answer_comes_after_the_key_is_gone` | 2 | 20 |
| `restore` | `no_restore_brings_a_value_back` | 6 | 37 |
| `restore` | `no_restore_brings_a_value_back` | 6 | 37 |

7 rules taken out, 0 not as required.
