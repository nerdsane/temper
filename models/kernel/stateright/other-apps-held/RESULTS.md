# Results of other-apps-held

> The first `other-apps`, which this copy began beside, was retired on 13 November (decision 204 (b)): each of its properties restated its own guard. Where this file names `other-apps` or `../other-apps`, it means that copy as it stood at main `12d937200`.

Every run below ran on workspace-temper-v2-2 through `ws-run`, on 10 November 2026 at about 08:19 UTC, at commit `3d5b5335b` (this model as committed then; only this file has changed in this folder since), with an address-space cap (`ulimit -v 12000000`) on a machine other work was sharing, so the seconds are only a guide. Every search ran to its end; none stopped. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/models-of-the-rest/results.txt`, which would pin each word and state count of the four sizes and the races, change a check, so they wait for Sesh's words (`run/LANDING.md` rule 7) on branch `work/models-held-d-cop-pins`.

## With no plant, at `../other-apps`'s sizes

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 65 | 103 | 8 | 0.0 | 11 hold | `a_send_is_refused_at_the_sender`, `a_message_a_deleted_sender_sent_lands` |
| `--size=gone` | 130 | 174 | 11 | 0.0 | 11 hold | `the_receiver_refuses_what_it_stopped_publishing` |
| `--size=changed-mind` | 65 | 103 | 8 | 0.0 | 11 hold | `a_send_is_refused_at_the_sender`, `a_message_a_deleted_sender_sent_lands` |
| `--size=all` | 712 | 1,074 | 12 | 0.0 | 11 hold | none |
| `--size=all --set COPIES=3 --set CHANGES=2` | 3,960 | | | | 11 hold | none |

The last is the round's control with a bound lifted, run by the plants harness, one thread (its lines give no generated count or depth). Every witness is reached at `all`, and each size leaves unreached what `../other-apps` leaves there.

Against `../other-apps`: `default` and `changed-mind` are the same 65; `gone` has 130, not 105, and `all` 712, not 579, for the ghost `receiver_gone_at`, what each position of the tenant's log showed, which tells apart two orders of the same deletes; the round's lifted control had 3,252.

## Each rule taken out

`races`, one thread. 8 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `the_sender_refuses_what_its_platform_log_says_cant_land` | `gone` | `a_send_to_a_gone_app_is_refused_at_the_sender` | 2 | 14 |
| `only_what_it_publishes` | `default` | `what_is_applied_was_published_and_fits` | 4 | 36 |
| `checked_against_what_it_serves_now` | `default` | `what_is_applied_was_published_and_fits` | 4 | 37 |
| `authorized_by_the_receiver` | `changed-mind` | `applied_messages_are_authorized_by_the_receiver` | 3 | 18 |
| `deduped_in_its_own_commit` | `default` | `a_message_applies_at_most_once` | 5 | 39 |
| `a_refusal_commits_too` | `changed-mind` | `a_refused_message_never_applies_after` | 6 | 65 |
| `an_outcome_with_no_sender_is_counted` | `gone` | `no_outcome_is_lost_uncounted` | 6 | 90 |
| `only_a_commit_sends` | `default` | `no_message_lands_with_no_commit_behind_it` | 1 | 10 |

Each takes the steps it takes in `../other-apps`.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/other-apps.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), one thread, each failing property searched again for its shortest run. Every plant's text occurs once in this model as in `../other-apps`, so none had to be rewritten. The round's `+probe` rows and `probe-holds` aren't run: each probe is one of this model's own properties, so the plain plant reads it. One run is new, this model's own, aimed at OA-1's full sentence.

| Plant | Size | Caught by (shortest steps) | In `../other-apps` |
|---|---|---|---|
| `control`, `control-gone`, `control-changed-mind`, `control-all` | each named | hold: 65, 130, 65 and 712 states | hold, 65, 105, 65 and 579 |
| `control-bounds-lifted` | `all` COPIES=3 CHANGES=2 | holds, 3,960 states | holds, 3,252 |
| `sender-sends-to-an-app-with-no-bundle` | `gone` | `a_send_to_a_gone_app_is_refused_at_the_sender` (2), `at_rest_a_committed_message_has_an_end` (6) | the first (2) |
| `a-refusal-at-the-sender-names-no-position` | `gone` | `a_refusal_at_the_sender_names_the_position_it_read` (2) | NOT CAUGHT |
| `the-receiver-checks-the-shape-at-the-send` | `default` | `what_is_applied_was_published_and_fits` (4) | the same (4) |
| `a-deploy-loses-the-dedup-entry` | `default` | `a_refused_message_never_applies_after` (6) | the same (6) |
| `a-deploy-loses-the-dedup-entry-of-a-refusal` | `changed-mind` | `a_refused_message_never_applies_after` (6) | the same (6) |
| `every-copy-is-lost` | `default` | `at_rest_a_committed_message_has_an_end` (5) | NOT CAUGHT; five witnesses |
| `a-deleted-sender-keeps-sending` | `all` | `no_copy_leaves_a_deleted_sender` (4) | NOT CAUGHT |
| `the-receivers-policy-before-what-it-publishes` | `changed-mind` | `a_refusal_of_what_it_does_not_publish_says_so` (4) | no property; one witness (OA-4) |
| `an-outcome-heard-twice-is-journaled-twice` | `default` | NOT CAUGHT, explained (65 states, the control's) | NOT CAUGHT, explained |
| `a-refusal-at-the-sender-names-the-position-before-the-delete` (new) | `all` | `a_refusal_at_the_sender_names_the_position_it_read` (4) | (not run there) |

So every plant of the round that breaks a promise SPEC makes is caught by a property, with a run, and the one that isn't breaks none.

**`an-outcome-heard-twice-is-journaled-twice` is explained**, as the round explained it: the receiver's dedup entry answers every copy with the outcome it first decided, so a second answer heard writes the same outcome into the sender's one slot, and the space is the control's.

The shortest runs, in this model's steps:

- `a-refusal-at-the-sender-names-no-position`: `Commit`, `RefuseAtTheSender`: refused with no position named.
- `a-refusal-at-the-sender-names-the-position-before-the-delete`: `Commit`, `GiveReceiverItsBundle`, `DeleteReceiver`, `RefuseAtTheSender`: the refusal names position 1, at which the log showed the receiver live with its bundle. The round's probe, which read only that some position was named, would pass this.
- `every-copy-is-lost`: `Commit`, `SenderReadsAndSends` twice, `Land` twice: both copies gone, nothing left to do, and the sender's log has no end for the message.
- `a-deleted-sender-keeps-sending`: `Commit`, `DeleteSender`, `GiveReceiverItsBundle`, `SenderReadsAndSends`.
- `the-receivers-policy-before-what-it-publishes`: `Commit`, `SenderReadsAndSends`, `ReceiverChanges(0)` (it stops publishing the action), `Land`: refused naming its policy, not that it doesn't publish the action.

## Not run

`models/other-apps-tie` doesn't exist, so nothing walks this model against code; `races` at any size but each rule's own; sizes past three copies and two receiver changes; a copy lost on the wire with no plant, the bound and the unknown end, which are `messages`'. This model's additions were written by the agent that reran the round's plants on it, so its own properties have had no independent plant round.
