# The isolation model

The models in `models/kernel/` check the kernel on the host: one actor's log, timers, messages, claims and the barrier. None of them checks what is ours above it, that one tenant or app cannot reach another. This one does. It is one Stateright model.

It covers part of the tenant promises. It has nothing for S-TENANT-03, 04, 05, 06 or 11: budgets, reached limits, failure staying in its actor or app, bounded parsers and bounded work. So nothing here checks that one tenant or app can't slow another, starve it or take it down.

## What it is

Two tenants, T0 and T1, each with two apps, A and B, and an id spare for an app made later. All four apps declare the same record type, `Order`, and all start with Order 1 under the same unique key value. Ann and Bob of T0 have the same numbers as Ann and Bob of T1, so only the tenant tells them apart. T0's apps have imported each other. T1's start unconnected. T0.B accepts a message only for a person who holds a grant in it. One commit is one atomic step.

Two sides, written apart:

- `src/model.rs` is what is under test. `World` is one flat set of maps, one function builds each key from its scope, and one authorizer decides. Nothing keeps apps apart by construction, so a rule removed makes keys actually collide.
- `src/truth.rs` is what SPEC says should happen. Each app is a state of its own. The function that decides for an app is handed that state and its own tenant's registry and nothing else, so by its type it cannot read another app's records or another tenant. Only a message and its answer write across two apps. It shares two small sorters of ops with `model.rs`, `Op::needs_a_bundle` and `Op::stands_for_every_refusal`, so a mistake in those is on both sides and the comparison can't see it.

`src/props.rs` compares them. Every caller's answer to every call is compared at every state, a call at an app that doesn't exist included, and after each step every field of every app. So each app matches a state that only its own calls, the messages sent to it, the answers to its own messages and its own tenant's registry could change. The registry is on that list because a send and a deploy read it (finding 4). This stands in for S-TENANT-07's two runs, and nothing is run twice. The others' direct calls are left out of it, but their messages stay in, because S-TENANT-07 excepts them. Run apart per app, without the registry, an app differs after one move, a sibling being made or deleted. Run apart per tenant, in a scratch run the model doesn't ship, nothing differs at 4 moves.

Truth has the same author as the flat store, so a misreading of SPEC written into both passes every comparison. It is short so it can be read against SPEC. That reading is one check on it, and the direct invariants below are the other.

## Promises

| Promise | Property |
|---|---|
| A caller reaches only what its tenant, app and grant allow | `a_caller_reaches_only_what_its_tenant_app_and_grant_allow` |
| A call or a follow-on never reads or writes a same-named record in another app. Only a message reaches one, and only as the rows below allow | `only_a_message_reaches_a_same_named_order_in_another_app` |
| A message goes only where its sender declared, is refused at the sender if that app is deleted or has no bundle, and arrives nowhere else | `a_message_goes_and_arrives_only_where_its_sender_declared` |
| A message changes its receiver only as the receiver allows. It carries the person behind it, a refusal writes only its own record, and a repeat keeps the first decision | `a_message_changes_its_receiver_only_as_the_receiver_allows` |
| Its answer goes only to the sender, and says what the receiver decided | `an_answer_goes_only_to_its_sender` |
| A grant comes only from the app's install, a holder of the role its statements let change it or, once it serves a bundle, the platform those statements let give it, never from a message or from a move's input | `an_apps_grants_are_only_what_its_install_its_changers_and_the_platform_gave` |
| A revoked grant stops at the next move | `a_revoked_grant_stops_at_the_next_move` |
| A follow-on acts as who armed it, with what that person holds when it fires | `a_follow_on_acts_as_its_starter_with_what_the_starter_holds_now` |
| Ids and unique keys in one app never collide with or reveal another's | `ids_and_unique_keys_never_collide_with_or_reveal_another_apps` |
| Deleting an app writes nothing in another, and changes no receiver's decision and no answer in another tenant. In its own tenant it changes one answer, by SPEC: a send to it is refused (S-WORK-06) | `deleting_an_app_writes_nothing_in_another_and_changes_only_the_answer_to_a_send_to_it` |
| Nothing opens or writes a deleted app, and its id never comes back | `a_deleted_app_is_gone_for_good` |
| A refused request is counted once in its own app, and only if it came from inside the tenant | `a_refusal_counts_once_in_its_app_and_only_from_inside_its_tenant` |
| Everything of an app matches truth's state for it, which only its own calls, the messages sent to it, the answers to its own and its tenant's registry can change | `every_app_matches_truth_given_its_own_calls_messages_answers_and_tenant_registry` |

All of those are one comparison with truth, so a mistake made on both sides passes them. These six compare nothing. They read the flat store and its authorizer and never truth, and where a state alone can't say who wrote what, they try the next step on a copy:

| Direct invariant | What it reads |
|---|---|
| `direct_no_call_reaches_across_a_tenant_without_a_declared_message` | Every call from another tenant is refused, and a send the authorizer lets through names the sender's alias. Nothing on the wire and no alias crosses a tenant. Each order sits under the app it was made in and was last written from that tenant |
| `direct_a_revoked_grant_stops` | A person whose grant is revoked is refused every call in that app, and a timer they armed is refused when it fires |
| `direct_a_message_gives_no_grant` | Delivering anything on the wire leaves every grant as it was |
| `direct_a_delete_stops_serving_and_drops_its_key` | What the registry calls deleted has no data key, is refused every call, would apply no message and fires no timer |
| `direct_another_tenants_refusal_is_not_counted` | A refused read from another tenant, tried at each app, leaves the counts as they were |
| `direct_receiver_authorization` | A delivery changes its receiver's records only if the receiver is served, the message is published, the sender is named and, where the receiver asks, the person behind holds a grant in it |

A scratch run made seven wrong changes the same way in `model.rs` and `truth.rs`: no tenant wall, imports across tenants, a revoke that does nothing, a receiver with no authorizer, a message that gives a grant, another tenant's refusal counted, and a delete that keeps its key and keeps serving. The old check passed all seven with nothing failed, and each now fails its direct invariant at 3 moves.

There are 35 witnesses in `src/props.rs`, one for each legal path, so that no property holds by nothing happening. A witness not reached fails the run. A state can't say when or why a record was written, so a witness for a path tries that path's next step and reads what it does. In the same scratch run, removing a path from both sides left its witness unreached, for each of the eight the review found still reached that way.

`props::RACES` lists 51 rules (52 before the last-owner rule went with owners), each with the SPEC entry it comes from and the promise that must fail without it, and six more rows that hold each direct invariant to a rule it stands for. `races` removes each in turn, from the checked code. A step that breaks a promise ends its run, so a failure names the step that broke it and its shortest run is printed. The promise named is not always the closest one: a Create that writes the wrong code in its own app fails `only_a_message_reaches_a_same_named_order_in_another_app`, and removing `KeyedByTenant(Grant)` fails `a_deleted_app_is_gone_for_good` too. A race's start is built through its own keys, so where a removed rule makes two start records or bundles share a key they have already collided, and the printed run is the first caller to see it.

It reads S-TENANT-01, 02, 07 and 09; S-AUTH-02, 03, 04, 06 and 07; S-POLICY-04 and 09; S-WORK-05 and 06; S-COMMIT-03 and 04; S-READ-01; S-OBSERVE-07. It is not wired into `checks/`.

## What it covers, entry by entry

| Entry | In the model | Not in it |
|---|---|---|
| S-TENANT-01 | Eight kinds of key, each with its tenant and its app removed in a race | Logs, blobs, caches, catalog and queues, the bucket prefix, and the actor in a scope. The minted handle: its route is structure |
| S-TENANT-02 | Same ids. A bundle keyed without its app, which stands for the planted type registry, since a bundle here holds no machine that could be replaced. The same-tenant and self-import checks at a deploy | No name is in any key, so "same names" means same numbers. Other declared names, the alias's namespace and case, shadowing platform names, contract shapes, the unknown outcome, reading published shapes. One record type. One alias per app, so "no two aliases" cannot arise |
| S-TENANT-03, 04, 05, 06, 11 | Nothing | All of it: budgets, reached limits, failure staying in its actor or app, parsers, work bounds |
| S-TENANT-07 | Moves, messages, reads, grant changes, deletes, one app's token on the other, and one refusal count | Install and upgrade beyond a new alias, policy changes, failure, restart, budgets, revealing specs, policies or telemetry, since no op reads a count, the importers list of S-EVOLVE-06, denial events |
| S-TENANT-09 | An app id no caller chooses, made by a person who as its install holds the role that changes it, with a person in the input refused. Before its first bundle. A delete that destroys the data key and retires the id | Tenant ids and tenant deletion, though its main plant (L2-010) is a tenant delete. Readable names, agents and their bindings, routes, caller text moving a key, a caller asking for an id, the 90-day copies |

## What holds only because the model leaves it out

- **The host and the log.** No crashes, fences or retries. The kernel models cover those. A commit here is also its barrier answered, so `a_revoked_grant_stops_at_the_next_move` rests on the barrier, which is theirs to check.
- **Delivery.** A message can repeat but is never lost, and its receiver's commit and its answer in the sender are one step. No bound, no unknown outcome, no order.
- **Callers.** A credential cannot be forged here. The races remove the authenticator's use of it, not its signature. Delivery takes only what is on the wire, so no message's sender can be forged either. No agents, anonymous callers, link grants, approvers, or an app acting on its own (cron, webhooks), so every message has a person behind it.
- **Ids and keys.** Ids are numbers, so no caller text can move a key, and a caller can name an app before it exists, which SPEC's opaque ids rule out. No caller asks for an app id. A unique key value is never given up, so no release can race.
- **Foreign ids.** There are none. A message's id is its sender's own number and `foreign` is never read before a send, so a sender names only an id it holds and every message hits the same-numbered record.
- **What a receiver publishes.** The sender states it in the send, and a receiver has no list of its own, so a false claim can't be written here.
- **Imports.** "And nothing else" (S-TENANT-02) holds because no op here could use an import any other way.
- **Grants and the role that changes an app.** Since decision 191 (l) the kernel has no app owners: who may grant, revoke, deploy and delete is the app's policy (S-POLICY-09 as `work/build/SPEC-DRAFT-owners-out.md` words it, Sesh's A2 and B1, decision 191 (p)). Here every app's statements give that to one role, `Level::Changer`, as UniKon's ports give it to their role owner. `RoleCalledOwner` is a role an app happens to call owner, which those statements treat as a writer, and `NoKernelRuleKeysOnARoleCalledOwner` keeps the kernel from reading the name. The install is one step: the maker brings the first bundle and UniKon's control plane, as the platform, gives the maker the changing role, so here the maker holds it from `CreateApp` on. The library's built-ins let the platform give and take any role, as UniKon's control plane calls (S-POLICY-09, decision 192 (d)). A grant names a role a bundle declares, so before an app's first bundle the platform gives nothing, and no one but the maker brings it (B1). So an app whose last holder of the changing role is gone gets one again from the platform (witness `the_platform_gives_the_changing_role_to_an_app_with_no_holder`), and no move is refused for leaving an app with no holder. So before its first bundle the maker may already grant, which S-POLICY-03 would refuse for want of a declared role, as the model allowed its owner before. The last-owner rule and its promise went with owners, as SPEC's S-POLICY-09 no longer promises a last owner once the draft is applied. S-POLICY-03 also lets an app's action give a grant through the library's follow-on and an approver give one within its envelope. None of that is here, and a kernel that does it would break `an_apps_grants_are_only_what_its_install_its_changers_and_the_platform_gave`. Erasure isn't here either.
- **Reads.** One record's point read. S-READ-01 covers lists, history, streams and the rest.
- **Inside an app.** One authorizer and one store, with no actors or messages between them.
- **Policy beyond three things:** a grant's level, whether a receiver names a sender, and whether it asks for the person behind.
- **Refusal counts.** Each costs a move to commit, so a refused read of Order 1 stands for every refused request, to keep the search small. A count is a set entry, so the "once" in its promise can't fail, and S-OBSERVE-07's "each key once" isn't modelled.
- **Any size but the one run, and the kernel's code.** It is exhaustive to 4 moves, with no proof for any size. It checks this model and not the kernel: the simulator must still hold the kernel's code to these promises.

## Findings

Four things this model found in SPEC. Each now has a reversible default line in the entries it names, and the model does what the line says. Sesh can overrule any of them.

1. **A refused request from another tenant changed the app it named.** S-OBSERVE-07 counts every refused request to an app in that app's control actor, and S-OBSERVE-03 and S-OBSERVE-06 put a denial event under that app. S-TENANT-07 says nothing one tenant does changes another's records or telemetry. One call by Ann of T0 at T1.A shows both can't hold. The default: it is counted where the caller's tenant can see it, not in the target app's control actor, so S-TENANT-07 wins over S-OBSERVE-07 and S-OBSERVE-03. The model checks only the second half, `direct_another_tenants_refusal_is_not_counted`, and has nowhere that stands for the caller's tenant. Its twin inside a tenant has no default: Ann's token for T0.A used at T0.B is refused and counted in T0.B, while S-AUTH-02's default puts that case in S-TENANT-07's two-app scenario, whose plant wants the other app's telemetry unchanged.
2. **A message a deleted app already sent still lands.** S-WORK-06 refuses a message to a deleted app and S-TENANT-09 destroys its keys, and neither said what happens to a message already on its way. The default: it lands, and its outcome has nowhere to be journaled, so it's dropped and counted. `a_message_from_a_deleted_app_still_lands` reads that path: sent, the sender deleted, then delivered. The model drops the outcome and leaves the count out. In the production system only a copy already sent can land, since no holder can read a sealed message once the key is gone, and this model's wire does not draw that line. It is also still open whether S-TENANT-09's delete finishes like S-LOG-08's erasure, answering only once every node has dropped the key or can't reply, a window this model's one atomic step hides.
3. **A stored foreign id follows its alias.** A foreign id is qualified by alias only, and a new version may point that alias elsewhere. The default: it follows, since S-LOG-12's re-pin needs it, and re-pointing an alias is a deliberate move the app's policy permits. This model has no foreign ids, so it can't show this. Its five-move walk, `a_re_pointed_alias_reaches_a_same_numbered_order_in_another_app`, shows only that a message follows a re-pointed alias to the same-numbered record in the new target. That is past the search, so `check` walks it step by step.
4. **S-TENANT-07's list of exceptions was short by two.** It says one app changes another's answers only by a message and by being listed as an importer. The default adds two reads SPEC itself asks for: S-WORK-06's sender, refused once its target is deleted or before its first bundle, and S-TENANT-02's deploy, checking its target's id. So a sibling's delete, first deploy or being made changes those two answers. The model allows them, and at 3 moves, with the registry fed in, a run apart per app differs in nothing else. Being made shows here only because this model's ids can be guessed.

Still with Sesh, and in the model as written:

- `a_sibling_writes_a_refusal_into_an_app_that_connected_to_nobody`: no consent is asked for an import, which is S-TENANT-02's default, so a changer of T1.A alone can connect T1.A to T1.B and send. T1.B's people did nothing, yet T1.B commits a refusal record, on its own budget (S-WORK-06). "Only if connected" is a wall only if the other side had a say.

Two things SPEC intends, which are worth knowing:

- `a_message_sent_before_a_revoke_still_lands`: a revoke stops the person's next move, not a message already committed, which the receiver decides under its own policy.
- A deploy may name a deleted app of its tenant, since S-TENANT-02 asks only that the id be of the same tenant. Every send to it is then refused.

## Runs

```sh
./run.sh check            # 4 moves, 8 threads
./run.sh races            # every rule removed, with the shortest run that breaks its promise
./run.sh races 4 AMessageBringsNoGrant
```

`run.sh` builds offline, then runs at nice 5 with at most 12G of memory. Moves are the moves callers commit; follow-ons and deliveries are free.

Results, 11 November 2026, after owners came out, on workspace-temper-v2-7 through `ws-run` at commit `1cc40e05e` (about 7:00 pm New York), with an address-space cap (`ulimit -v 12000000`), on a shared machine:

- `check 4 4`: 912,392 unique states, 4,449,877 generated, depth 9, exhaustive, 89.1 s on 4 threads. All 13 promises and all 6 direct invariants hold, and all 35 witnesses are reached, with the five-move walk's. There are more states than before, since no move is refused for leaving an app with no one who can change it, and the platform gives and takes roles where a bundle is served.
- `check 3 4`: 47,758 unique states, exhaustive, passed, the row `checks/models-of-the-rest/results.txt` pins.
- `races 4` and `races 3`: 57 of 57 rows, each with its rule removed, broke their promise or invariant. The row for `TheLastOwnerStays` went with the rule.

Results, 8 November 2026, before owners came out:

- `check`, 4 moves: 466,105 unique states, 1,773,844 generated, depth 9, exhaustive, 79 s on 8 threads on a busy machine (load about 45 on 16 cores). All 14 promises and all 6 direct invariants hold, and all 34 witnesses are reached. At 3 moves, with 27,538 states, they already are. The five-move run of finding 3 is walked after it, with every promise read at each step.
- `races`, 4 moves: 58 of 58 rows, each with its rule removed, broke their promise or invariant, in runs of up to 4 steps.
