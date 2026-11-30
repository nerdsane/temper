# Used as a user, unit by unit

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

Each unit's first user: an agent that did not write the unit, using what it added from outside, from `docs/` alone, with HTTP over TCP against a running `temper-serve`. What ran, on what commit, and what it answered.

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

**What has no way in.** Two holders serving one actor at once, which is what the fence at the reply is for, and the case the models and the proof are mostly about. A second life of node 1 ends the first by its lease, and node 2 never comes up beside node 1. `docs/FIRST-RUN.md` ("One node, and nothing between actors") and `docs/NOT-WIRED.md` say a node runs alone; the row "`temper_host::node::barrier`, `members`, `CommitListeners` ... | a node's `main`, with a read of the lease records through the runtime | start-path, deploy-one-node" names who owes a production node's membership, and the row "A production node runs with no seam ... | the lead, deploy-one-node" says a production node's reply passes the owner check and no lease's.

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

## authoring-pilot (B-15)

9 November 2026, 20:24 to 20:42 UTC, on `workspace-temper-v2-8`, whose load was 107 to 122 on 16 threads, at `df51d385` (main merged in at about 20:20 UTC). An earlier run at `b4ea14bc`, before main's evolution check for a first version landed and before the copy of `pages` below was added, gave the same answers to the same requests.

**What the unit added, used from outside.** It added a way to measure whether an agent can write an app from a plain description: what a Quint author is told (the library's own text and one small app, `docs/AUTHORING-PILOT.md`, "What a Quint session is told"), one try through the pilot's generator and the built admission (`checks/authoring-pilot/admit`, with `fill.rs`), three bundles fresh agents wrote, the sessions that wrote them, and the numbers its check prints. So I did what a session does, as an agent writing an app from a plain description: wrote one of my own (`authoring-pilot/description.txt`, a shelf of books lent among friends) against the library's text and the small app, tried it through `admit`, and then served it, and the pilot's own `pages` bundle, on a running `temper-serve` over HTTP on TCP. I am no fresh agent: I had read `docs/first-run/spec.qnt` and the pilot's `pages` bundle before writing, so my tries say nothing of B-15's numbers.

**How it ran.** `cargo build -p temper-serve -p temper-admission` through `ws-run`, then `authoring-pilot/use.sh`: each app through `admit`, the same generator's whole form of it kept to propose, a SeaweedFS bucket in docker by the digest `checks/44-serve-runs` pins, keys made for the run and never printed, `tools/first-run/token.py` for credentials, and one life of the node started with `--stores` and no `--app`, as `tools/first-run/run.sh` starts its first. Each app is a new app of one tenant: `temper-admission` writes its verdict to the app's store and the owner's `POST /apps/<id>/bundles` deploys it to the running node. `una` and `ben` are people, and `agent` is an agent for `una`. The whole of what it printed is `authoring-pilot/run-df51d385.txt`.

### The tries, through `checks/authoring-pilot/admit`

| Tried | Answer |
|---|---|
| `books.qnt`, my first try | `admission: admitted`, `moves=4 moves_with_modules=0 rules=0`. No refusal, so one try |
| `books-rules.qnt`, the same with the one rule its description could hold, "a book's loans are never below zero" | at `df51d385`: `admission: admitted`, `rule loans_never_negative proven`, `bound ... explored to depth 51: 1508 states, 15000 moves tried; cvc5 6511 z3 8816 checker 47; ran out of states per rule`. At `b4ea14bc`: `admission: refused ...: the evolution check against stored records: it has not landed`, with the same rule proven |
| The pilot's `pages` | `admission: admitted`, as `checks/83-authoring-pilot` holds |
| `pages-readable.qnt`: the pilot's `pages` with one statement added, `Permit CallerPerson ReadsOf Page AllFields` | `admission: admitted` |
| `python3 -I checks/authoring-pilot/sessions.py report` | the six `judged elsewhere: authoring-pilot: ...` lines of `ratchet.txt`, as `docs/AUTHORING-PILOT.md` gives them |

### My app, `shelf`, over HTTP

| Tried | Answer |
|---|---|
| Admission into the app's store, then `POST /apps/<id>/bundles` as `una` | `admitted 64b367c6...`; `200 {"bundle":"64b367c6...","position":3,"nodes_confirmed":true}` |
| `GET .../$metadata` | `200`, the `Book` entity with `status`, `title`, `loans` (`Edm.Decimal`), `borrower` (`Edm.Untyped`) and the four actions |
| `Book('dune')/App.add {"title":"Dune"}` as `una` | `200 ... "position":0, "mark":"recorded"` |
| `Book('blank')/App.add {"title":""}` | `422 {"code":"guard","why":"A book needs a title.", ... "printed":"(input title != )"}` |
| `App.add` as `agent` | `403 not_allowed`, `"words":"Refused by the app's policy, where no statement permits it; a person would pass. ..."` |
| `App.borrow` as `agent`, key `borrow-1`; the read as `una`, then as `agent` | `200` at position 1; both reads `"status":"Lent","loans":1,"borrower":{"Some":"ab6635c2..."}` |
| Key `borrow-1` again | `200 ... "position":1,"mark":"replayed"` |
| `App.give_back` as `agent` | `403 not_allowed`, a person would pass |
| `App.give_back` as `ben` | `422 {"code":"guard","why":"Only the borrower can give this book back.", ...}` |
| `App.retire` as `una` while lent | `409 {"code":"wrong_status", ... "statuses":["OnShelf"]}` |
| `App.give_back` as `una`, whose agent borrowed it; the read | `200` at position 2; `"status":"OnShelf","loans":1,"borrower":"None"` |
| `App.borrow` as `ben`; the read; `App.give_back` as `ben` | `200` at 3; `"loans":2`, another borrower; `200` at 4 |
| `App.retire` as `una`; `App.borrow` as `ben`; the read | `200` at 5; `409 wrong_status`; `"status":"Retired","loans":2` |
| `Book('nowhere')/App.borrow` | `404 {"code":"no_such_record", ...}` |
| No credential, a read and a move | `401 {"code":"no_credential"}` each |

So the app I wrote from my description did what the description says, on every line of it I tried.

### The pilot's `pages`, over HTTP, and the same with a read statement

| Tried | Answer |
|---|---|
| Both deployed, `nodes_confirmed:true`; `Page('db')/App.raise` as `una` in each | `200` at position 0 in each |
| `GET Page('db')` in the pilot's bundle, as `una`, the person who raised it | `403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"nothing"}, ... "nothing in this version would pass"}`, and the same at 330 s and 630 s. The bundle has no read statement, so no caller can read a page, and neither has the small app every session is shown |
| The same read in the copy | `200 ... "level":0,"status":"Waiting","handler":"None"` |
| `Page('web')`: raise and acknowledge as `agent`; resolve as `agent`; as `ben`; as `una`; acknowledge again | `200`, `200`; `403` a person would pass; `422 "Only the handler can resolve this page."`; `200`; `409 wrong_status` |
| `App.escalate` on the copy's page as `una`, then with the platform's credential | `403` "the platform would pass"; `403 {"code":"not_allowed"}` |
| The copy's `Page('db')` at 330 s, nobody having acknowledged it | `200 ... "position":1, ... "level":0,"status":"Waiting"`, `updated` the same as `created`: something committed at position 1 and wrote no field |
| The same at 630 s | the same, still position 1: no second fire |
| Acknowledge in each; the copy's read | `200` at position 2 in each; `"status":"Acknowledged","level":0` |

So `pages`, which the pilot counts as passed in 3 sessions of 3, never escalates on a running node: its escalation's fire takes a position and changes nothing, and nothing arms it again. That is what `docs/AUTHORING-PILOT.md` says a scratch scenario saw ("the fire committed as `PolicyRefused`"), now on a running node. The node's log has a `said` line for each request's move and none for the fire, so from outside the only sign is a position that moved.

### What `docs/` doesn't say, and what didn't run

- **What an author reads.** `docs/` has no author's guide. `docs/AUTHORING-PILOT.md` names what a session is told, the library's text in `crates/temper-quint/src/library.rs` and `checks/explorer/gate_apps/all_proven.qnt`, and I read those. How to run one try is only in the header of `checks/authoring-pilot/admit`, and the generator a user can run is the `fill` that `admit` builds under `target/checks/83-authoring-pilot/`, since `temper-bundle` isn't on main.
- **Who a fire acts as.** Nothing in the library's text says a timer's move goes through the policy as the principal of the commit that armed it. Nothing I was given says how to write a page that escalates, and I didn't try one.
- **Reads.** Nothing an author is told says a record with no read statement can be read by no one. The small app has none. `docs/AUTHORING-PILOT.md` says the three pilot bundles "looked right" against their descriptions except for `orders`' lines, and `pages` has no read statement. I added mine because `docs/first-run/spec.qnt` has one.
- **A rule.** At `df51d385` a bundle with a rule is admitted. `docs/AUTHORING-PILOT.md` ("passing means ... admission stops only at the evolution check, which has not landed", "Admission's later steps") and its row in `docs/NOT-WIRED.md` ("every bundle with a rule stops at the evolution check") still say it is refused. `sessions.py` already waits on the vacuity and seed checks instead. And what `sessions.py` tells a session of the plain set, "The gate can admit an app with no rule and no module today", is no longer the whole story.
- **Didn't run.** `sessions.py run`, which needs `claude` on the laptop and money. `docs/NOT-WIRED.md`'s row `checks/authoring-pilot/sessions.py` says nothing runs it again. Also `orders` and `leave` on a node, any fault, more than one node, and a restart.

### The apps and the script

`authoring-pilot/description.txt` is my app's description, `books.qnt` the app as I wrote it, with its marked parts empty for the generator, and `books-rules.qnt` the same with its rule. `pages-readable.qnt` is the pilot's `pages` with one statement added. `use.sh` is the script of the run, from the root of a checkout with both programs built, with docker and the bucket's image: `bash docs/used-as-a-user/authoring-pilot/use.sh docs/used-as-a-user/authoring-pilot/books.qnt docs/used-as-a-user/authoring-pilot/books-rules.qnt`. It keeps its run under `~/user-authoring-pilot/`.

## small-checker (S-VERIFY-03)

9 November 2026, on `workspace-temper-v2-10`: at `bb889c80` (main's `882c2bb7` with only this folder added), 20:45 to 20:53 UTC, load 105 to 135 on 16 threads; at `47fc665a`, main merged in, from 22:21, load 56; and at `348fb6df`, the same with `gauge-div` and Quint's answer added, from 22:30, load 33. Every answer the runs share was the same in each, each bundle's hash, verdicts and bounds included, but `gauge-mod`'s hash, as its comment changed between them.

**What the unit added, and its way in.** The proof language's terms, the rule table and the small checker, the only judge of a `proven` verdict. Nothing names the checker from outside: a person meets it through `temper-admission` on a bundle with rules, whose rule step goes explorer, cvc5, then the checker, with Z3 as a second opinion (`docs/NOT-WIRED.md`, the row "S-VERIFY-03, S-VERIFY-04, ... | users' apps through the install checks' rule step, which `temper-admission`'s `main` reaches by `judge_rules`"), and through what a node then does under that verdict. Ethos, Logos and the mutation corpus run only in the checks (the row "C-06, ... `checks/43-small-checker` | plants, proofs and coverage, not wiring"). So what was used is each rule's verdict, its basis, and a running node under it over HTTP.

**How it ran.** `small-checker/use.sh` through `ws-run`, on the pattern of `tools/first-run/run.sh` and `with-rules.sh`: a SeaweedFS bucket in docker by the digest `tools/first-run/run.sh` pins, keys made for the run in files and never printed, a node with `--stores` and no app, a tenant, an issuer and an app per bundle, each bundle's marked part written by `checks/authoring-pilot/fill.rs`, `temper-admission` into each app's own store while the node ran, then each owner's deploy and moves on the same node. The apps were written for this: a `Gauge` whose `tick` adds one to `ticks`, sets `lag` to `lead` and adds one to `lead`, and in `gauge-mod` and `gauge-div` takes one from `x`.

### What admission said

| Bundle | Rule | What it is | Verdict | Its bound |
|---|---|---|---|---|
| `gauge`, admitted, exit 0 in 5.9 to 24.7 s | `ticks_never_negative`, `ticks >= 0` | true, by induction | `proven` | explored to depth 51: 2577 states, 15000 moves tried; cvc5 6496 z3 8748 checker 47; ran out of states per rule |
| | `lag_never_negative`, `lag >= 0` | true, but not by induction on itself alone | `runtime-enforced` | the same search; cvc5 6132 z3 0 checker 0 |
| | `under_500_ticks`, `ticks < 500` | false at the 500th tick, past the search's depth | `runtime-enforced` | the same search; cvc5 6165 z3 0 checker 0 |
| `gauge-false`, refused, exit 1: `a verdict for every rule: rejected under_3_ticks` | `under_3_ticks`, `ticks < 3`, and `gauge`'s three | false at the 3rd tick | `rejected-false`; the three as in `gauge` | depth 4, 16 states, and `false, on this run: [Request { action: Name("start"), record: OpaqueId(s0, 2), input: {} }, ...]`, start and three ticks. The other three: depth 9, 35 states, `ran out of nothing` |
| `gauge-pair`, refused | `two_under_1000`, `every_two(.., (one, other) => one.ticks + other.ticks < 1000)`, and `gauge`'s three | across two records; past any search's reach, and kept true by `under_500_ticks` at run time | `rejected-needs-coordination`; the three as in `gauge` | depth 20, 1745 states, ran out of states per rule; cvc5 7771 z3 0 checker 0 |
| `gauge-mod`, refused | `remainder_never_negative`, `ticks <= 100 or x % 2 >= 0` | false at the 101st tick | `rejected-false` | depth 102, 2704 states; the run: start and 101 ticks |
| | `halves_round_down`, `ticks <= 100 or (x / 2) * 2 <= x` | false at the 101st tick, on that same run | `runtime-enforced` | depth 125, 3756 states, 15000 moves tried; cvc5 0 z3 0 checker 0; ran out of states per rule |
| `gauge-div`, refused | `halves_round_down` alone | the same | `rejected-false` | depth 102, 2704 states; the run: start and 101 ticks |
| `gauge` again, into a store of its own | | | `admitted 80e67809...` | the verdict the same bytes as the first, sha256 `895a99ccb38093b9...` |

The pinned Quint, 0.33.0, says `-101 / 2` is `-50` and `-101 % 2` is `-1`, so both rules of `gauge-mod` are false at the 101st tick in Quint as in the step.

Each verdict file (10 to 23.6 KB) holds `kernel 1`, `verifier 1`, `proof-checker 6`, `reviewer 0`, `budget 4`; each tool with its version and sha256 (`cvc5 1.4.2`, `z3 4.15.4`, `verus 0.2026.10.26`, `rustc 1.99.1`); eleven `trusted-base` lines, the last "the small checker's Rust, until C-12's Verus proof of it lands"; four `not-yet-proven` lines (that the checker's Rust applies exactly the rule table, the translation, the step, the explorer's search), each saying what is proved and by which check and what is left; one `bound` per rule; what step didn't run; and the policy sheet, each rule with its verdict.

### Over HTTP, on the node that ran all along

| Tried | Answer |
|---|---|
| `POST /apps/<gauge>/bundles` | `200 {"bundle":"80e67809...","position":3,"nodes_confirmed":true}` |
| The same for `gauge-false`, `gauge-pair`, `gauge-mod`, `gauge-div` | `422 {"code":"refused_by_admission","why":"a verdict for every rule: rejected under_3_ticks"}`, and the same naming `two_under_1000`, `remainder_never_negative`, `halves_round_down` |
| `start` on each of those four apps | `422 {"code":"no_bundle"}` |
| `Gauge('one')` of `gauge`: `start`, then 499 `tick`s one after another | 500 times `200`; the read: `"position":499`, `"ticks":499,"lag":498,"lead":499` |
| The 500th `tick`, twice | `422 {"code":"rule_broken","why":"A gauge ticks fewer than 500 times.","refused_by":{"kind":"rule","rule":"under_500_ticks","sentence":"A gauge ticks fewer than 500 times."},"would_pass":{"kind":"another_state"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the rule under_500_ticks, which says: ..."}` each; the node's log `said Refused { reason: RuleBroken { rule: Name("under_500_ticks"), ... } }` twice; the read still 499 at position 499 |
| `stop`, then the read | `200` at position 500, `"phase":"Stopped","ticks":499` |
| `Gauge('two')`: `start`, `tick` | `200`, `200`; `"ticks":1` |

### Right

Each rule got one verdict. `proven` came only where the checker did work, and Z3 was asked only there. Two rules no proof reached, each inside one actor and neither shown false, were `runtime-enforced`, and the one of them that is false at the 500th tick was refused at run time on exactly that move, naming the rule, as S-VERIFY-06's plant has it. A run found decided its rule, and a rule across two records that nothing covers was refused at install, with no warning. Every refused bundle stayed off the node. A search that stopped was printed as a bound, and admission again gave the same bytes.

### Wrong

**One rule, two verdicts, and the run that breaks it printed beside the wrong one.** `halves_round_down` alone is `rejected-false` on a run of 102 moves. Beside `remainder_never_negative`, which comes first in the file and which the same state breaks, it is `runtime-enforced`, its bound saying the search went to depth 125 and found nothing, while the verdict file prints that very run of 102 moves, under the other rule. SPEC's S-VERIFY-03 says a run found decides the rule and runtime-enforced is never one a search showed false, and S-VERIFY-04 that a coverage claim is exactly true. My reading, from outside only: once a state breaks one rule, the search goes no further from it for any rule, so a second rule that state breaks is never charged with it. `gauge-false` reads the same way: beside `under_3_ticks`, the other three rules' searches end at depth 9 on 35 states, `ran out of nothing`, where alone they go to depth 51 and run out of states. So far it is seen only in bundles that are refused anyway, but there each other rule's verdict and bound can be wrong, and an author who fixes the false rule finds the next one false only on the next admission.

### What has no way in

- **A refusal's suggested fix.** No verdict line and no 422 carries one: `rejected-false` gives its run, and `rejected-needs-coordination` says nothing of an entity group. `docs/NOT-WIRED.md` names it: the row `Problem::suggestion`, on the install checks printing a refusal with no suggestion, unit first-path, and `suggested_fix` in the row on a rule's verdict from the actual solvers and the small checker, units first-path and small-checker.
- **A liveness rule, and an agent's helper facts or proof steps.** `docs/` shows only `rule(every(..))`, `every_pair` and `every_two`, and says nothing of a leads-to or of how a helper is given. `promises/held.txt`'s S-VERIFY-03 row holds both as not yet ("a liveness rule, which no question reads yet, so none is proven", "the agent's helper facts through admission's order"). `docs/NOT-WIRED.md` names neither.
- **The kernel facts a verdict assumes.** SPEC asks for them in every verdict's basis, with their strength today; no verdict here names any. `promises/held.txt` holds it ("a verdict's kernel facts"); `docs/NOT-WIRED.md` doesn't name it.
- **Ethos, Logos, the mutation corpus, Z3's counterexample check.** In the checks, by design.

### What `docs/` doesn't say

- That a node now needs `--messaging`, `--node-authority`, `--node-certificate` and `--node-key`, with `tools/first-run/node-keys.sh` to make the last three. At `81e383f0` this script, which started its node as `tools/first-run/with-rules.sh` did at `882c2bb7`, stopped there: `serve: will not serve: usage: every flag but --app, --stores, --vault-store and --overdue-fires is needed`. Main's `run.sh` and `with-rules.sh` pass them now, and `docs/FIRST-RUN.md`'s "Again, by hand" names none of them.
- What a rule may be written as: which forms, operators and aggregates the loader takes, and which the prover takes (`halves_round_down` and `remainder_never_negative` went to no solver, cvc5 0). These apps took their forms from the apps under `docs/used-as-a-user/`.
- What a verdict's words mean: `runtime-enforced` checked on every move, `ran out of states per rule`, a search's depth per rule and per bundle, and what `rejected-needs-coordination` asks a person to do. A run is printed in Rust's debug form, a record as `OpaqueId(s0, 2)`.

### The apps and the script

`small-checker/gauge.qnt`, `gauge-false.qnt`, `gauge-pair.qnt`, `gauge-mod.qnt` and `gauge-div.qnt` are the apps as written, their marked parts empty for the generator, and `small-checker/use.sh` the script of the last run. From the root of a checkout, with docker and the bucket's image: `bash docs/used-as-a-user/small-checker/use.sh`. It builds what it runs, and keeps its run under `~/user-small-checker/`.
