# The other-apps model

A message to another app, with the app around it moving. `messages` has delivery with faults, at `o0`, and an other app's deploys. `isolation` has aliases, deletes and a receiver's door, with no faults, no bound and a sender stating what the receiver publishes. Neither has both. This joins what S-WORK-06 says happens at each end. It is checked to a stated size and proves nothing for any size.

## What it is

Two apps of one tenant and one message. A commit holds the message, and the sender's holder reads the tenant's log: a receiver deleted or with no bundle is refused there, naming the position read. A copy can repeat and land late, and an outcome goes back. A later version of the receiver can stop publishing the action, change its shape or change its policy. Either app can be deleted at any point.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `the_sender_refuses_what_its_platform_log_says_cant_land` | S-WORK-06 | `a_send_to_a_gone_app_is_refused_at_the_sender` |
| `only_what_it_publishes` | S-WORK-06 | `what_is_applied_was_published_and_fits` |
| `checked_against_what_it_serves_now` | S-WORK-06, S-EVOLVE-06 | the same |
| `decided_by_its_own_door` | S-WORK-06, S-TENANT-07 | `what_is_applied_passed_the_receivers_door` |
| `deduped_in_its_own_commit` | S-WORK-06, S-WORK-05 | `a_message_applies_at_most_once` |
| `a_refusal_commits_too` | S-WORK-05, S-WORK-06 | `a_refused_message_never_applies_after` |
| `an_outcome_with_no_sender_is_counted` | S-WORK-06's default | `no_outcome_is_lost_uncounted` |
| `only_a_commit_sends` | S-WORK-05, S-WORK-06 | `no_message_lands_with_no_commit_behind_it` |

The rules are the author's own. No plant agent has tried this model.

## What it leaves out

The fence and takeovers, which `messages` has. A pinned contract and its comparison at admission, foreign ids and a re-pointed alias, which `isolation` shows by a walk. Who the message acts for. The bound and the window: an unknown end is `messages`' M-4 and L-4. Two messages' order.

## How the code is tied

`docs/NOT-WIRED.md`: "`ToOtherApp`, `ModuleCall` and `Grant` follow-ons wait in their commit, delivered by nothing here", unit `messages-between-apps`. So nothing is tied until that lands, and S-WORK-06 has no scenario on `main`.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=gone
cargo run --release --offline --locked -- check --size=changed-mind
cargo run --release --offline --locked -- races
```
