# The other-apps-held model

> The first `other-apps`, which this copy began beside, was retired on 13 November (decision 204 (b)): each of its properties restated its own guard. Where this file names `other-apps` or `../other-apps`, it means that copy as it stood at main `12d937200`.

`../other-apps` with what the second plant round (`../plant-round-2/RESULTS-2.md`, its OA-1 to OA-4) found it doesn't read, beside it as C-11's default puts anything new. `../other-apps` is unchanged. A message to another app, with the app around it moving: what S-WORK-06 says happens at each end. `messages` has delivery with faults, at `o0`, and an other app's deploys; `isolation` has aliases, deletes and a receiver's authorizer. It is checked to a stated size and proves nothing for any size.

## What it is

Two apps of one tenant and one message. A commit holds the message, and the sender's holder reads the tenant's log: a receiver deleted or with no bundle is refused there, naming the position read. A copy can repeat and land late, and an outcome goes back. A later version of the receiver can stop publishing the action, change its shape or change its policy. Either app can be deleted at any point.

## What is new against `../other-apps`

Three ghosts, each set where what it records happens, and four properties:

| Property | Finding | SPEC | Reads |
|---|---|---|---|
| `a_refusal_at_the_sender_names_the_position_it_read` | OA-1 | S-WORK-06, S-LOG-11: "refuses a message to an app the tenant's platform log shows deleted or with no bundle yet, naming the position it read" | a refusal names a position the log has reached, at which the log showed the receiver gone or with no bundle: the ghost `receiver_gone_at`, what each position of the tenant's log showed, appended where an entry is appended to it |
| `at_rest_a_committed_message_has_an_end` | OA-2 | S-WORK-06: "delivered after the commit ... at least once" | with nothing left to do, a committed message of a live sender to a live receiver has an outcome in the sender's log or was refused at the sender |
| `no_copy_leaves_a_deleted_sender` | OA-3 | S-WORK-06's default, S-TENANT-09: only what a deleted app "already sent still lands" | the ghost `sent_after_the_sender_was_deleted`, set where a copy leaves from whether its sender was deleted then |
| `a_refusal_of_what_it_does_not_publish_says_so` | OA-4 | S-WORK-06: the receiver "refuses an action it does not publish whatever its policy says" | a refusal of a message the receiver didn't publish when it decided names `NotPublished`: the ghost `unpublished_when_decided`, set where the receiver decides |

The round's probe for OA-1 read only that a position was named; this reads the full sentence, so a refusal that names the position of an earlier send, or one before the delete, fails too. Every property of `../other-apps` is kept as it was.

OA-2 holds here because no copy is lost: the bound past which a message "ends unknown in the sender's log" is `messages`' (M-4, L-4), as `../other-apps` says, so the property names no unknown end and excludes a message whose receiver was deleted, which only that bound would end. OA-4 is minor in the round (the refusal's reason was read only by a witness); it is taken up here so that every plant of the round that changes what SPEC says is caught by a property.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `the_sender_refuses_what_its_platform_log_says_cant_land` | S-WORK-06 | `a_send_to_a_gone_app_is_refused_at_the_sender` |
| `only_what_it_publishes` | S-WORK-06 | `what_is_applied_was_published_and_fits` |
| `checked_against_what_it_serves_now` | S-WORK-06, S-EVOLVE-06 | the same |
| `authorized_by_the_receiver` | S-WORK-06, S-TENANT-07 | `applied_messages_are_authorized_by_the_receiver` |
| `deduped_in_its_own_commit` | S-WORK-06, S-WORK-05 | `a_message_applies_at_most_once` |
| `a_refusal_commits_too` | S-WORK-05, S-WORK-06 | `a_refused_message_never_applies_after` |
| `an_outcome_with_no_sender_is_counted` | S-WORK-06's default | `no_outcome_is_lost_uncounted` |
| `only_a_commit_sends` | S-WORK-05, S-WORK-06 | `no_message_lands_with_no_commit_behind_it` |

The rules are `../other-apps`'s author's. `../plant-round-2` planted that model; `plants.py` here runs its plants against this one, and `RESULTS.md` says what each found. This model's additions were written by the agent that reran them, so they have had no independent plant round.

## What it leaves out

What `../other-apps` leaves out: the fence and takeovers, which `messages` has; a pinned contract and its comparison at admission, foreign ids and a re-pointed alias, which `isolation` shows by a walk; who the message acts for; the bound and the window, an unknown end being `messages`' M-4 and L-4; two messages' order. A copy lost on the wire with no plant.

## How the code is tied

Not tied: `docs/NOT-WIRED.md` says `ToOtherApp` follow-ons wait in their commit, delivered by nothing on `main` yet (unit `messages-between-apps`).

## Runs

On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=gone
cargo run --release --offline --locked -- check --size=changed-mind
cargo run --release --offline --locked -- check --size=all
cargo run --release --offline --locked -- races
python3 -I plants.py
```
