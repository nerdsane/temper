# Used as a user, unit by unit

Each unit's first user: an agent that did not write the unit, using what it added from outside, from `docs/` alone, with real HTTP against a real `temper-serve`. What ran, on what commit, and what it answered.

## kernel-models-on-host (C-11, S-CLUSTER-05)

9 November 2026, 18:30 to 18:55 UTC, on `workspace-temper-v2-5`, whose load was 62 to 96 on 16 threads throughout.

**What the unit added has no way in, by design.** It added models and a proof: `models/kernel/stateright/on-host/` (log, timers, messages, claims and calls with the fence at the reply, their race models, `host-store`), `models/kernel/verus/on-host/` and `checks/74` to `77`. No route, flag or program of a node reaches any of them. `docs/NOT-WIRED.md` says so in its row "C-06, C-07, C-11, C-12, C-17, ... | plants, proofs and coverage, not wiring | core-proofs, kernel-models-on-host". So what was used from outside is what those models and that proof say a node on this host does for each actor: every answered move is in every later restore, each move commits at most once, a retry gets its first receipt, and at most one holder's work becomes visible.

**How it ran.** `cargo build -p temper-serve -p temper-admission` through `ws-run`. A SeaweedFS bucket in docker by the digest `checks/44-serve-runs` pins, keys made for the run in files and never printed, `tools/first-run/token.py` for credentials, and the steps of `tools/first-run/run.sh`: a first life with no app, a tenant, its issuer and an app, then `temper-admission`, then the node started again with `--app`, then the owner's deploy. The app is `tally`, below, written for this: one record whose `bump` adds exactly one, so a move done twice or lost shows in the count. Its generated part was written by hand on the pattern of `docs/first-run/spec.qnt`, since `docs/` names no generator a user can run.

### At 8446e3bd: admission refused every bundle

```text
$ temper-admission --bundle tally.qnt --store <the app's store>
admission: will not run: the proof checker is not the one this release's key names
exit 1
```

The same of `docs/first-run/spec.qnt`. That is `docs/DST-FINDINGS.md` 64, fixed on main by `f5dcea7f8` while this ran, so everything below is at `b57684ee`.

### At b57684ee

| Tried | Answer |
|---|---|
| Admission of `tally.qnt` | `admission: admitted 8fcd9bf545d2...`, verdict `1-1-6-0-3.verdict`, exit 0 |
| Each start of a node | stopped on 0 to 4 tries before one came up, every time with `node: stopped: S3 startup conditional-write probe failed: Create was told Failed("deadline elapsed")` (and `Stale`, `Duplicate`): `docs/DST-FINDINGS.md` 62, still open. Each try below is a new start after 5 s |
| `POST /apps/<id>/bundles` | `200 {"bundle":"8fcd9bf545d2...","position":3,"nodes_confirmed":false}` |
| `Tally('one')`: `App.open`, then 20 `App.bump` one after another, each with its own `Idempotency-Key` | `200` at positions 1 to 20 in order; the read: `"position":20`, `"count":20` |
| The 5th bump's key again | `200 {..."position":5,...,"mark":"replayed"}`, the first was `"position":5,...,"mark":"recorded"`; the count stays 20 |
| The same key in a later life, after `kill -9` | `"position":5`, `"mark":"replayed"`; the count stays 20 |
| `Tally('two')`: 40 bumps at once, 40 keys, `kill -9` of the node once 5 had answered | 5 answered `200`, at positions 1 to 5 (keys two-21, two-22, two-9, two-23, two-24); the other 35 got no answer (curl `000`) |
| A new life on the same disk, the read | `"position":5`, `"count":5`: all 5 answered moves, and none of the 35 unanswered |
| All 40 keys again, one after another | the 5 answered ones `replayed` at their first positions; the 35 others `recorded` at 6 to 40; the read `"position":40`, `"count":40` |
| An earlier run of the same, `kill -9` after 0.4 s | none of 40 had answered; the new life read `"count":0`; all 40 again gave positions 1 to 40 and `"count":40` |
| `Tally('three')` opened on node 1's life A3; then a second life of node 1 (`--node 1`, its own `--data` and port) started while A3 still ran | the second life came up on its 5th try; A3 ended itself with `node: stopped: could not establish the node lease`, so it was gone before any later request reached it |
| 10 rounds of a bump to A3, then one to the second life, then 20 at once to each | A3: 30 of 30 no answer (`000`, its process had ended). The second life: 30 of 30 `200`, at positions 1 to 30, no position given twice |
| Both killed; a third life of node 1 on an empty disk, so all it knows is the bucket; the read | `"position":30`, `"count":30`, `"created"` the same as the open's on A3 |
| All 60 keys again on that life | the 30 answered ones `replayed` at their first positions; A3's 30 `recorded` at 31 to 60; the read `"position":60`, `"count":60` |
| The bucket after that run, keys under each actor | one area per life that held the actor, `e1`, `e2`, `e3`, and every earlier area still there: `Tally-three/e1` 2, `e2` 30, `e3` 31; `Tally-two/e1` 2, `e2` 41, `e3` 1; and an `owner.json` each |
| Node 2 (`--node 2`, its own `--data` and port) started beside node 1's running life | two tries stopped on the probe, as above; the third printed `serve: ... serves <hash>, as a verdict holds it` and `node: Max open files ...`, then nothing for 180 s, never `listening on`, never stopped |

So, on one node: every answered move was in every later restore, from the same disk and from the bucket alone; no move committed twice; a retry gave its first receipt, marked `replayed`; and a move that got no answer had not committed. A second life of the same node ended the first one by the node lease, not by a fence at a reply.

**What has no way in.** Two holders serving one actor at once, which is what the fence at the reply is for, and the case the models and the proof are mostly about. A second life of node 1 ends the first by its lease, and node 2 never comes up beside node 1. `docs/FIRST-RUN.md` ("One node, and nothing between actors") and `docs/NOT-WIRED.md` say a node runs alone; the row "`temper_host::node::barrier`, `members`, `CommitListeners` ... | a node's `main`, with a read of the lease records through the runtime | start-path, deploy-one-node" names who owes a real node's membership, and the row "A real node runs with no seam ... | the lead, deploy-one-node" says a real node's reply passes the owner check and no lease's.

**What `docs/` doesn't say.** That `--node` names a node, and what a second one does: `temper-serve --help` answers `serve: will not serve: usage: no such flag`, and nothing says a second node waits with no word. How to write a spec's generated part, which this app had to copy by hand.

### The app and the script

`kernel-models-on-host/tally.qnt` is the app as admitted, and `kernel-models-on-host/use.sh` the script of the last run, which runs from the root of a checkout with both programs built, with docker and the bucket's image, as `bash docs/used-as-a-user/kernel-models-on-host/use.sh docs/used-as-a-user/kernel-models-on-host/tally.qnt`, and keeps its run under `~/user-kmoh/`. The run with the second life of node 1 was the same script with `--node 1` in its third part and its kill after 0.4 s.

## idempotent-retries (S-COMMIT-03)

9 November 2026, 19:44 to 19:56 UTC, on `workspace-temper-v2-8`, whose load was 97 to 144 on 16 threads throughout. Four runs of one script: at `7200b8e6`, `2d978680` and `5aa43a5a`, each main's `8501466f` with only this folder added, and the last at `024e9725`, main's `d9a9fadb` merged in. The last run gave every answer below the same as the third.

**How it ran.** `cargo build -p temper-serve -p temper-admission -p temper-check -p temper-ir` through `ws-run`, warm. The app is `jars`, below, written for this: a `Jar` record with `open`, `put` and `take` of some coins, and `ripen`, a move only a timer makes, 3 s after `open`, adding 100. Its marked part was written by `checks/authoring-pilot/fill.rs`, the generator `user-big-app.md` names. A SeaweedFS bucket in docker by the digest `checks/44-serve-runs` pins, keys made for the run in files and never printed, credentials from `tools/first-run/token.py`, and the steps of `tools/first-run/run.sh`: a node with `--stores` and no app, a tenant, its issuer and an app, `temper-admission` while the node ran, the owner's deploy, which answered `"nodes_confirmed":true`. Ann is the owner, and Cara another person of the same tenant. Which headers a write takes, and their form, came from the app's own `openapi.json` and `client.py`, since `docs/` names only `Idempotency-Key`, in `run.sh`.

### A record's moves: what S-COMMIT-03 promises holds

| Tried | Answer |
|---|---|
| `GET openapi.json` | headers `idempotency-key` (required, a string, no length given), `if-match` (an integer), `x-temper-pinned-version` (a string; `info.version` is the bundle's hash), `x-temper-min-position`. `client.py` sends a fresh `uuid4` key when given none |
| `put` with no `Idempotency-Key`, and with an empty one | `400 {"code":"no_idempotency_key"}` each |
| Keys of 64, 128 and 255 bytes; of 256, 512, 1024, 1025 and 4096 | the first three `200 recorded`; the rest `400 no_idempotency_key`, refused like a missing one. `run:a/b c?d=é` is taken |
| `put {"coins":5}` under `k-put-1`, then again, then as `{ "coins" : 5 }` | `200` at position 5 `recorded`, then `replayed` at 5 twice, the same receipt but its mark |
| `k-put-1` with `{"coins":6}`; on `ripen`; Cara's `put {"coins":5}` under it; `k-open-a`, `open`'s key, on a `put` | `409 key_conflict`, "another idempotency key would pass", each |
| `k-put-1` on `take`, a move only the role `taker` may make | `403 not_allowed`: the policy answers first for a move the caller may not make, and no first receipt |
| `k-put-1` on `Jar('b')` | `200 recorded` at b's position 1, then `replayed`: another actor, another write |
| The record and its `$history` | no key in either |
| 20 `put {"coins":1}` at once under one key | 1 `recorded`, 19 `replayed`, all at position 1; one coin added |
| 10 at once under one key with 10 bodies | 1 `recorded`, 9 `409 key_conflict`; only that one's coins added |
| A read's headers | no `ETag`; `x-temper-bundle: <hash>` |
| `If-Match: 6`, then `If-Match: "7"`, at the record's positions; `If-Match: W/"8"` | `200`, `200`, `400 malformed_if_match` |
| `k-if-1` with `If-Match: 8`, then the same once the record is at 9 | `200 recorded` at 9, then `replayed` at 9, not refused |
| A new key with that `If-Match: 8` | `412 record_moved`, "an If-Match at the position the record stands at would pass" |
| `k-put-1`, committed at 5, with `If-Match: 8` | `replayed` at 5 |
| `k-if-1` with another body and `If-Match: 8` | `409 key_conflict` |
| `k-if-r` with `If-Match: 8`, refused `412`; then `k-if-r` at the record's position; then `k-if-r` with `If-Match: 8` again | `412 record_moved`, then `200 recorded` at 10, then `replayed` at 10: a refusal kept no key |
| `x-temper-pinned-version` of the served hash; of 64 zeros, a hash the app never had; `k-put-1` with the zeros | `200 recorded`, `200 recorded`, `replayed` at 5 |
| `open` of `Jar('d')`, the same key again at once, `ripen` by hand, the same key 8 s later | `recorded` at 0, `replayed` at 0, `422 guard` "Only the clock ripens a jar.", `replayed` at 0; the read: 100 coins at position 1, and `$history` holds one `open` and one `ripen` |
| `kill -9`, a new life on the same disk and bucket, then `k-put-1`, `k-if-1` with `If-Match: 8`, and `k-race` | `replayed` at 5, 9 and 1, the same receipts; `k-put-1` with another body and as Cara `409 key_conflict`; every count as it was |

### The platform's log: wrong answers

`POST /apps` reaches the tenant's platform log, one actor, so a key there is one key: the positions below follow on.

| Tried | Answer | Right? |
|---|---|---|
| Ann's `{"readable_name":"z one"}` under `k-z`, then `"z two"` under `k-z`, then `"z one"` again | app `6b789c20...` at 8, app `2364d388...` at 9, then `6b789c20...` at 8 again | No: another body under one key made a second app, not a typed conflict. `docs/NOT-WIRED.md` says so, in the row "A platform log compares a key with its action and principal, not its params", and names this unit, idempotent-retries, as its owner |
| Ann's `{"readable_name":"w one"}` under `k-w`, then Cara's same body under `k-w` | app `73e3a197...` at 10, then app `dcf1280c...` at 11 | No: another person under one key made a second app, not a typed conflict. The same row of NOT-WIRED says the principal is compared |
| Ann's `{"readable_name":"w one"}` under `k-w` again | `409 {"code":"name_taken"}` | No: her own retry, the same key, body and person as a move that committed, is refused, not given her first receipt. Cara's again gives hers, `dcf1280c...` at 11 |
| The same with `k-app-1` and `"second"`, Ann's `"third"` and Cara's `"second"` between; then after `kill -9`, in a new life | `name_taken` for Ann's `"second"` in both lives; `"third"` replays `7993ddda...` at 6 | No, as above |
| `POST /tenants {}` as the platform, twice under one key | the same tenant both times | Yes |

### What has no way in

- **A retry across a deploy.** A second version over a deployed one is refused at the route, `new_version_not_checked_yet` (`docs/NOT-WIRED.md`, unit evolution-check).
- **A repeat after a role is taken.** `POST /apps/<id>/grants` with `{"subject":"subject-cara","role":"taker"}` answered `422 {"code":"bad_grant"}`, after Cara had made an app of her own, and `/grants/take` `404 no_such_grant`. `tools/first-run/run.sh` itself, run in a bucket of its own at the end of the script, got `422 bad_grant` for its role too, where `checks/44-serve-runs` wants that answer to be 200. So a repeat under a role since taken, and a refusal by a guard that later passes, weren't tried.
- **Follow-ons' keys for messages, and a caller sending a follow-on's key.** A node has no Messaging (`docs/NOT-WIRED.md`, messages-between-actors), and `docs/` doesn't give a follow-on key's inputs. A timer's follow-on was tried, above.
- **An inbound webhook's key.** No inbound route (`docs/NOT-WIRED.md`, routes-and-webhooks).
- **The 30-day window.** Nothing from outside moves a node's clock.

**What `docs/` doesn't say.** A key's bound, 255 bytes, which `openapi.json` doesn't give either. That `If-Match` is a bare position, or one in quotes, and that a read sends no `ETag` to copy. That the pin is `x-temper-pinned-version`, and what a pin of a hash the app never served does: it committed as if unpinned. What `bad_grant` means: it has no `words`.

### The app and the script

`idempotent-retries/jars.qnt` is the app as written, with its marked parts empty for the generator, and `idempotent-retries/use.sh` the script of the last run. From the root of a checkout, with docker and the bucket's image: `bash docs/used-as-a-user/idempotent-retries/use.sh`. It builds what it runs, and keeps its run under `~/user-ir/`.
