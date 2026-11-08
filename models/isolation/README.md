# The isolation model

The models in `models/kernel/` check the kernel on the host: one actor's log, timers, messages, claims and the barrier. None of them checks what is ours above it, that one tenant or app cannot reach another. This one does. It is one small Stateright model.

## What it is

Two tenants, T0 and T1, each with two apps, A and B. All four apps declare the same record type, `Order`, and all start with Order 1 under the same unique key value. Ann and Bob of T0 have the same numbers as Ann and Bob of T1, so only the tenant tells them apart. T0's apps have imported each other. T1's start unconnected. T0.B accepts a message only for a person who holds a grant in it.

One commit is one atomic step. Nothing keeps apps apart by construction: `World` is one flat set of maps, and one function builds each key from its scope, so a rule removed makes real keys collide.

The model runs every step in `real`, and each app's own inputs again in `alone[app]`, through the same code. That is S-TENANT-07's two-run check, and the properties read `alone` as the truth, never the door's answer.

## Promises

| Promise | Property |
|---|---|
| A caller reaches only what its tenant, app and grant allow | `a_caller_reaches_only_what_its_tenant_app_and_grant_allow` |
| A same-named record in another app is never read or written | `a_same_named_order_in_another_app_is_never_read_or_written` |
| A message arrives only where declared, and the receiver decides it | `a_message_arrives_only_where_declared`, `a_message_changes_its_receiver_only_as_the_receiver_allows` |
| Its answer goes only to the sender | `an_answer_goes_only_to_its_sender` |
| A revoked grant stops at the next move | `a_revoked_grant_stops_at_the_next_move` |
| A follow-on acts as its starter, with what the starter holds when it fires | `a_follow_on_never_acts_with_more_than_it_had` |
| Ids and unique keys in one app never collide with or reveal another's | `ids_and_unique_keys_never_collide_with_or_reveal_another_apps` |
| Deleting an app leaves the others untouched, and it never comes back | `deleting_an_app_leaves_the_others_untouched`, `a_deleted_app_is_gone_for_good` |
| An app always has an owner | `every_live_app_keeps_an_owner` |
| Each app's records and answers match a run without the others | `every_app_behaves_as_if_the_others_were_not_there` |
| A stored foreign id reaches only the app it came from | `a_stored_foreign_id_reaches_only_the_app_it_came_from` |

There are 25 witnesses in `src/props.rs`, one for each legal path: a person given a grant writes, a message applies where declared, a refused answer returns to its sender, a follow-on applies as its starter, and so on. A witness not reached fails the run.

`props::RACES` lists 30 rules, each with the SPEC entry it comes from and the promise that must fail without it. `races` removes each in turn. It reuses this one model, so a race is the checked code with one rule gone.

Entries this reads from: S-TENANT-01, 02, 07 and 09; S-AUTH-02, 03, 04, 06 and 07; S-POLICY-04 and 09; S-WORK-05 and 06; S-COMMIT-03 and 04; S-READ-01. It is not wired into `checks/`.

## What it does not cover

- **The host and the log.** No crashes, fences, retries, duplicate delivery or message order. The kernel models cover those. A commit here is also its barrier answered, and a unique key's claim is one step.
- **Inside an app.** An app has one door and one store here: no actors or messages between them.
- **Slowing another app down.** No budgets, failure containment or bounded parsers (S-TENANT-03, 05, 06, 11), and timing channels are out of SPEC's promise too.
- **Callers.** No agents or binding marks, anonymous callers, link grants, an app acting on its own (cron, webhooks), or approvers.
- **Policy beyond three things:** a grant's level, whether a receiver names a sender, and whether it asks for the person behind.
- **Tenant deletion, secrets, readable names, erasure, and telemetry** other than one refusal count.
- **Any size but the one run, and the real code.** The run is exhaustive to 4 moves, with no proof for any size. It checks this model and not the kernel: the simulator must still hold the real code to these promises.

## Findings

The last three rules in `props::RACES` are not in SPEC as written. The model needs them, and without each a promise fails:

1. **A refused request from another tenant changes the app it named.** S-OBSERVE-07 counts every refused request to an app in that app's control actor, while S-TENANT-07 says nothing one tenant does changes another's records or telemetry. One call by Ann of T0 at T1.A breaks it.
2. **A message from a deleted app still applies.** S-WORK-06 refuses a message to a deleted app and says nothing about one from a deleted app. Send, delete the sender, deliver: the receiver writes as an app whose id is retired for good. S-WORK-09 also has no place to journal its outcome.
3. **A stored foreign id follows its alias to another app.** A foreign id is qualified by alias only, and nothing stops a new version pointing the alias at another app. Send, make T0.C, point the alias at it, send again: the same id now reaches T0.C's same-named record. S-LOG-12's re-pin to a restored app does need ids to follow, so a fix has to tell those two cases apart.

One witness shows what SPEC's default allows: `a_sibling_writes_a_refusal_into_an_app_that_connected_to_nobody`. No consent is asked for an import (S-TENANT-02), so an owner of T1.A alone can connect T1.A to T1.B and send. T1.B's owner did nothing, yet T1.B commits a refusal record, on its own budget (S-WORK-06). "Only if connected" is a wall only if the other side had a say.

`a_message_sent_before_a_revoke_still_lands` is what SPEC intends, but worth knowing: a revoke stops the person's next move, not a message already committed, which the receiver decides under its own policy.

## Runs

```sh
./run.sh check            # 4 moves, 8 threads
./run.sh races            # every rule removed, with the shortest run that breaks its promise
./run.sh races 4 AForeignIdKeepsItsApp
```

`run.sh` builds offline, then runs at nice 5 with at most 12G of memory. Moves are the moves callers commit; follow-ons and deliveries are free.

Results, 8 November 2026:

- `check`, 4 moves: 406,970 unique states, 1,488,498 generated, depth 9, exhaustive, between 29 s and 56 s on 8 threads on a busy machine. All 13 promises hold and all 25 witnesses are reached.
- `races`, 4 moves: 30 of 30 rules, each removed, broke their promise, in runs of 0 to 4 steps.
