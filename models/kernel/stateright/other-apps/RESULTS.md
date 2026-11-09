# Results of the other-apps model

Run on a workspace at commit `e8618871a`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 65 | 103 | 8 | 0.1 | 7 hold | `a_send_is_refused_at_the_sender`, `a_message_a_deleted_sender_sent_lands` |
| `--size=gone` | 105 | 161 | 11 | 0.0 | 7 hold | `the_receiver_refuses_what_it_stopped_publishing` |
| `--size=changed-mind` | 65 | 103 | 8 | 0.0 | 7 hold | `a_send_is_refused_at_the_sender`, `a_message_a_deleted_sender_sent_lands` |
| `--size=all` | 579 | 992 | 12 | 0.1 | 7 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `gone` | `a_send_to_a_gone_app_is_refused_at_the_sender` | 2 | 13 |
| `default` | `what_is_applied_was_published_and_fits` | 4 | 36 |
| `default` | `what_is_applied_was_published_and_fits` | 4 | 37 |
| `changed-mind` | `what_is_applied_passed_the_receivers_door` | 3 | 18 |
| `default` | `a_message_applies_at_most_once` | 5 | 39 |
| `changed-mind` | `a_refused_message_never_applies_after` | 6 | 65 |
| `gone` | `no_outcome_is_lost_uncounted` | 6 | 74 |
| `default` | `no_message_lands_with_no_commit_behind_it` | 1 | 10 |

8 rules taken out, 0 not as required.
