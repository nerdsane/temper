# The isolation model

The models in `models/kernel/` check the kernel on the host: one actor's log, timers, messages, claims and the barrier. None of them checks what is ours above it, that one tenant or app cannot reach another. This one does. It is one Stateright model.

## What it is

Two tenants, T0 and T1, each with two apps, A and B, and an id spare for an app made later. All four apps declare the same record type, `Order`, and all start with Order 1 under the same unique key value. Ann and Bob of T0 have the same numbers as Ann and Bob of T1, so only the tenant tells them apart. T0's apps have imported each other. T1's start unconnected. T0.B accepts a message only for a person who holds a grant in it. One commit is one atomic step.

Two sides, written apart:

- `src/model.rs` is what is under test. `World` is one flat set of maps, one function builds each key from its scope, and one door decides. Nothing keeps apps apart by construction, so a rule removed makes real keys collide.
- `src/truth.rs` is what SPEC says should happen. Each app is a state of its own. The function that decides for an app is handed that state and its own tenant's registry and nothing else, so by its type it cannot read another app's records or another tenant. Only a message and its answer write across two apps.

`src/props.rs` compares them. Every caller's answer to every call is compared at every state, a call at an app that doesn't exist included, and after each step every field of every app. So each app matches a state that only its own calls, the messages sent to it and the answers to its own messages could change. That is what S-TENANT-07's two runs compare, without running twice. The others' direct calls are left out of it, but their messages stay in, because S-TENANT-07 excepts them.

Truth has the same author as the flat store, so a misreading of SPEC written into both passes. It is short so it can be read against SPEC, and that reading is the check on it.

## Promises

| Promise | Property |
|---|---|
| A caller reaches only what its tenant, app and grant allow | `a_caller_reaches_only_what_its_tenant_app_and_grant_allow` |
| A call or a follow-on never reads or writes a same-named record in another app. Only a message reaches one, and only as the rows below allow | `only_a_message_reaches_a_same_named_order_in_another_app` |
| A message goes only where its sender declared, is refused at the sender if that app is deleted or has no bundle, and arrives nowhere else | `a_message_goes_and_arrives_only_where_its_sender_declared` |
| A message changes its receiver only as the receiver allows. It carries its real person, a refusal writes only its own record, and a repeat keeps the first decision | `a_message_changes_its_receiver_only_as_the_receiver_allows` |
| Its answer goes only to the sender, and says what the receiver decided | `an_answer_goes_only_to_its_sender` |
| A grant comes only from the app's maker or owners, never from a message or from a move's input | `an_apps_grants_are_only_what_its_maker_and_owners_gave` |
| A revoked grant stops at the next move | `a_revoked_grant_stops_at_the_next_move` |
| A follow-on acts as who armed it, with what that person holds when it fires | `a_follow_on_acts_as_its_starter_with_what_the_starter_holds_now` |
| Ids and unique keys in one app never collide with or reveal another's | `ids_and_unique_keys_never_collide_with_or_reveal_another_apps` |
| Deleting an app writes nothing in another, and no later answer or decision in another differs from what it would be without the delete | `deleting_an_app_leaves_the_others_untouched` |
| Nothing opens or writes a deleted app, and its id never comes back | `a_deleted_app_is_gone_for_good` |
| A refused request is counted once in its own app, and only if it came from inside the tenant | `a_refusal_counts_once_in_its_app_and_only_from_inside_its_tenant` |
| A live app always has an owner | `every_live_app_keeps_an_owner` |
| Everything of an app matches the state its own calls, the messages sent to it and the answers to its own could make | `every_app_matches_a_run_with_only_its_own_calls_and_the_messages_sent_to_it` |

There are 34 witnesses in `src/props.rs`, one for each legal path, so that no property holds by nothing happening. A witness not reached fails the run.

`props::RACES` lists 52 rules, each with the SPEC entry it comes from and the promise that must fail without it. `races` removes each in turn, from the checked code. A step that breaks a promise ends its run, so a promise fails only for what broke it, and its shortest run is printed. A race's start is built through its own keys, so where a removed rule makes two start records or bundles share a key they have already collided, and the printed run is the first caller to see it.

It reads S-TENANT-01, 02, 07 and 09; S-AUTH-02, 03, 04, 06 and 07; S-POLICY-04 and 09; S-WORK-05 and 06; S-COMMIT-03 and 04; S-READ-01; S-OBSERVE-07. It is not wired into `checks/`.

## What it covers, entry by entry

| Entry | In the model | Not in it |
|---|---|---|
| S-TENANT-01 | Eight kinds of key, each with its tenant and its app removed in a race | Logs, blobs, caches, catalog and queues. The minted handle: its route is structure |
| S-TENANT-02 | Same names and ids. A bundle keyed without its app, which stands for the planted type registry. The same-tenant and self-import checks at a deploy | Other declared names, the alias's namespace and case, shadowing platform names, contract shapes, the unknown outcome. One record type. One alias per app, so "no two aliases" cannot arise |
| S-TENANT-03, 04, 05, 06, 11 | Nothing | Budgets, reached limits, failure, parsers, work bounds |
| S-TENANT-07 | Moves, messages, reads, grant changes, deletes, one app's token on the other, and one refusal count | Install and upgrade beyond a new alias, policy changes, failure, restart, budgets, revealing specs or policies, the importers list of S-EVOLVE-06, denial events |
| S-TENANT-09 | An app id no caller chooses, made by a person who becomes its first owner, with an owner in the input refused. Before its first bundle. A delete that destroys the data key and retires the id | Tenant ids and tenant deletion, readable names, agents and their bindings, routes, caller text moving a key, a caller asking for an id, the 90-day copies |

## What holds only because the model leaves it out

- **The host and the log.** No crashes, fences or retries. The kernel models cover those. A commit here is also its barrier answered, so `a_revoked_grant_stops_at_the_next_move` rests on the barrier, which is theirs to check.
- **Delivery.** A message can repeat but is never lost, and its receiver's commit and its answer in the sender are one step. No bound, no unknown outcome, no order.
- **Callers.** A credential cannot be forged here. The races remove the door's use of it, not its signature. No agents, anonymous callers, link grants, approvers, or an app acting on its own (cron, webhooks), so every message has a person behind it.
- **Ids and keys.** Ids are numbers, so no caller text can move a key. No caller asks for an app id. A unique key value is never given up, so no release can race.
- **Reads.** One record's point read. S-READ-01 covers lists, history, streams and the rest.
- **Inside an app.** One door and one store, with no actors or messages between them.
- **Policy beyond three things:** a grant's level, whether a receiver names a sender, and whether it asks for the person behind.
- **Refusal counts.** Each costs a move to commit, so a refused read of Order 1 stands for every refused request, to keep the search small.
- **Any size but the one run, and the real code.** It is exhaustive to 4 moves, with no proof for any size. It checks this model and not the kernel: the simulator must still hold the real code to these promises.

## Findings

One conflict in SPEC, which needs a ruling:

1. **A refused request from another tenant changes the app it named.** S-OBSERVE-07 counts every refused request to an app in that app's control actor, and S-OBSERVE-03 and S-OBSERVE-06 put a denial event under that app. S-TENANT-07 says nothing one tenant does changes another's records or telemetry. Both can't hold: one call by Ann of T0 at T1.A breaks it. Decision 67's reading of S-TENANT-07's check does not save it, since a control actor is one of the app's actors. The model has to pick, so it follows S-TENANT-07: `AnotherTenantsRefusalIsNotCounted` is the one rule in `props::RACES` that no SPEC entry states.

Two questions where SPEC is silent. The model does what SPEC writes and shows what happens, and no promise here breaks:

2. **Should a message from a deleted app still land?** S-WORK-06 refuses a message to a deleted app. S-TENANT-09 destroys its keys and retires its id. Neither says what happens to a message it had already committed. As written it lands, and the receiver records a write by an app that no longer exists: `a_message_from_a_deleted_app_still_lands`. Its outcome has nowhere to be journaled, so S-WORK-09 is not met for it. In the real system only a copy already sent can land, since no holder can read a sealed message once the key is gone, and this model's wire does not draw that line. A receiver that refused such a message would read a platform log at a named position, and SPEC gives no barrier for a delete, so a window would stay open that this model's one atomic step hides.
3. **Should a stored foreign id follow its alias to another app?** A foreign id is qualified by alias only, and nothing stops a new version pointing that alias elsewhere. T0.B sends and gets back a foreign id from T0.A. A person makes T0.C, which names T0.B and holds its own Order 1. T0.B's next version points the alias at T0.C and sends again, and the same stored id reaches T0.C's record. This takes six moves, past the search, so `check` walks it step by step and prints it as `a_stored_foreign_id_reaches_a_same_named_order_in_another_app`. S-LOG-12's re-pin to a restored app needs ids to follow, so a rule against it has to tell those two cases apart.

One wording gap, smaller:

4. **S-TENANT-07's list of exceptions is short by two.** It says one app changes another's answers only by a message and by being listed as an importer. S-WORK-06 has a sender refused once its target is deleted, and S-TENANT-02 has a deploy check its target's id, so a sibling's delete or making also changes those two answers. The model allows both.

Three things SPEC intends, which are worth knowing:

- `a_sibling_writes_a_refusal_into_an_app_that_connected_to_nobody`: no consent is asked for an import (S-TENANT-02), so an owner of T1.A alone can connect T1.A to T1.B and send. T1.B's owner did nothing, yet T1.B commits a refusal record, on its own budget (S-WORK-06). "Only if connected" is a wall only if the other side had a say.
- `a_message_sent_before_a_revoke_still_lands`: a revoke stops the person's next move, not a message already committed, which the receiver decides under its own policy.
- A deploy may name a deleted app of its tenant, since S-TENANT-02 asks only that the id be of the same tenant. Every send to it is then refused.

## Runs

```sh
./run.sh check            # 4 moves, 8 threads
./run.sh races            # every rule removed, with the shortest run that breaks its promise
./run.sh races 4 AMessageBringsNoGrant
```

`run.sh` builds offline, then runs at nice 5 with at most 12G of memory. Moves are the moves callers commit; follow-ons and deliveries are free.

Results, 8 November 2026:

- `check`, 4 moves: 466,105 unique states, 1,773,844 generated, depth 9, exhaustive, 67 s on 8 threads on a busy machine (load about 45 on 16 cores). All 14 promises hold and all 34 witnesses are reached. At 3 moves, with 27,538 states, they already are. The six-move run of finding 3 is walked after it, with every promise read at each step.
- `races`, 4 moves: 52 of 52 rules, each removed, broke their promise, in runs of 1 to 4 steps.
