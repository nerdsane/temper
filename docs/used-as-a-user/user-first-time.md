# Used as a user: a person's first time

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

A person with no help, going from nothing to a working app from `docs/FIRST-RUN.md`, `docs/first-run/spec.qnt` and `tools/first-run/run.sh`, and reading code only after something failed. The app is a shelf of tools people borrow: `Loan`, with `lend`, `renew` and `give_back`, and the rule that a loan is renewed at most twice. It is invented for this, and its four versions are in `user-first-time/apps/`.

All of it ran on `workspace-temper-v2-9`, with `curl` from another process, a SeaweedFS in docker (`chrislusf/seaweedfs:latest`, which pulled the digest `docs/FIRST-RUN.md` names), and keys made there for the run and never printed. Findings are numbered as in `docs/DST-FINDINGS.md`.

## Run 1, at `1aaa8c75`: nothing could be admitted

| Tried | Answered |
|---|---|
| `cargo build -p temper-serve -p temper-admission` | Built, in 19m 31s on a host at load 61-76 of 16 threads |
| `docker run ... docker.io/chrislusf/seaweedfs:latest ...` as "Again, by hand" writes it | Ran |
| Making the bucket | `docs/FIRST-RUN.md` says to have one and prints `make bucket 200`, with no command. `aws --endpoint-url ... s3 mb` worked |
| `temper-serve --help` | `serve: will not serve: usage: no such flag` |
| `temper-serve` | `serve: will not serve: usage: every flag but --app and --overdue-fires is needed`. It names none of them: only `tools/first-run/run.sh` does |
| `temper-admission --help` | `admission: will not run: usage: temper-admission --bundle <file> --store <directory>` |
| `POST /tenants`, `POST /tenants/<t>/issuers` as platform, `POST /apps` as rosa | 200 each, as `docs/FIRST-RUN.md` shows |
| `GET /apps`, `GET /apps/<id>`, `GET /apps/<id>/bundles` as rosa | 404 `undeclared_route`: a person can't list her apps or see one |
| `POST /apps/<id>/bundles` with the app's text | 503 `admission_unknown` |
| `temper-admission --bundle shelf.qnt --store <the app's store>` | `admission: will not run: the proof checker is not the one this release's key names`, of every bundle. Finding 57, fixed at `6207b3e8` by `user-breaker` |

## Run 2, at `d638a821`: the whole path, cut off by an outage

This ran from about 16:55 to 17:40 UTC, when the session was cut off. What each request answered printed to that session and was lost with it, so this part gives what the node's own log kept: each request's status, and what each actor said. Run 3 is the same path on a newer main, as printed.

### Writing the app

`docs/first-run/spec.qnt` is the only app in `docs/`. It says a generator writes its marked part, and no generator is on main (`docs/NOT-WIRED.md`: `temper-bundle`, on branch `work/bundle-tool`), so a person writes that part by hand, copying the notes app's shape. Nothing in `docs/` says how to write a rule or a guard that refuses with a sentence: `rule(...)` and `require(...)` came from reading the library. That is the first of the gaps in `docs/` listed at the end.

| The app given to admission | Admission said |
|---|---|
| The record, its moves and statements, with no generated part | refused, at parse: `GeneratedPartMissing`, line 2 |
| With a generated part a person wrote that is not the generator's to the byte | refused, at parse: `GeneratedPartDiffers`, line 28 |
| `shelf-broken.qnt`: the rule `every(loan_record_rows, one => one.renewals <= 2)`, and `renew` unguarded | refused: `a verdict for every rule: rejected at_most_two_renewals`, with `rule at_most_two_renewals rejected-false` |
| `shelf-fixed.qnt`: the same, with `renew_guard = require(t.renewals < 2, "A loan is renewed at most twice.")` | refused, with `rule at_most_two_renewals proven`: `the evolution check against stored records: it has not landed, so this step can't run`. A new app has no stored records |
| `shelf-no-rule.qnt`: the guard, and no rule | admitted, `46411c69...` |
| `shelf-no-rule-v2.qnt`: renewed at most three times | admitted, `091119d1...` |

So an app refused for a broken rule could be fixed, and the fixed rule was proven, but no app with a rule can be admitted: the install checks stop at a step that hasn't landed. The app served from here on has the guard and no rule.

### Using it

The node was started again told of the app and `46411c69...`, as `tools/first-run/run.sh` does. Each line is the request, the status the node logged, and what the record's actor said.

| Request, as rosa | Status | The actor said |
|---|---|---|
| `POST Loan('hammer')/App.lend` before any deploy | 422 | |
| `POST /apps/<id>/bundles` with `shelf-no-rule.qnt` | 200 | |
| `POST Loan('hammer')/App.lend {"borrower":"rosa"}` | 200 | `Applied { position: 0 }` |
| `GET Loan('hammer')` | 200 | |
| `renew`, `renew`, `renew` | 200, 200, 422 | `Applied` 1 and 2, then `Refused { reason: Guard { sentence: "A loan is renewed at most twice." } }` |
| `Loan('saw')`: `lend`, `give_back`, `renew`, `give_back` | 200, 200, 409, 409 | `WrongStatus` for the last two |
| `GET Loan`, `GET Loan?$top=10`, `GET Loan?$filter=...`, `GET Loan?$count=true` | 503 each | Records can't be listed |
| `GET Loan/$count` | 404 | |
| `GET $metadata`, `GET openapi.json`, `GET client.py`, `GET $sheet` | 200 each | |
| `GET Loan('hammer')/$history` | 200 | |
| `GET $commits`, `GET Loan('hammer')/$offered`, `GET Loan('hammer')/$value` | 503 each | not served yet, as `docs/NOT-WIRED.md` says |
| A move with no `Idempotency-Key` | 400 | `docs/` names the header only in `run.sh` |
| A body that isn't JSON, an undeclared key, a missing key, a key of the wrong type, an empty body | 400 each | `BadInput`, naming the key and why |
| `POST Loan('saw2')/App.renew` with no body at all, on a move that takes none | 400 | `run.sh` always sends `{}` |
| `App.burn`, a move the app hasn't | 404 | `UndeclaredAction` |
| `Book('x')/App.lend`, a set the app hasn't | 403 | The policy decides first (decision 99) |
| `lend` of `hammer` again | 409 | `RecordExists` |
| `renew` of `nothing` | 404 | `NoSuchRecord` |
| `Loan(%27hammer%27)` | 200 | The same record as `Loan('hammer')` |
| `Loan(hammer)`, `Loan/hammer`, `DELETE`, `PATCH`, `PUT`, `HEAD` of a record | 404 each | |
| The same key and body twice | 200, 200 | `Applied`, then `Replayed` |
| The same key with another body, another move or another record | 409 each | `KeyConflict` |
| No credential, and `Bearer nonsense` | 401 each | |
| `Loan('')/App.lend`, and `GET Loan('')` | 503 each | An empty id reads as an outage. Finding 58 |
| `Loan('<id>')/App.lend` with ids of 150, 180, 255 and 300 bytes | 200 and 200, then no answer within curl's 120 s for the 255- and 300-byte ids | The node logged `the store gave up on ...: File name too long (os error 36)` 270 times for the 255-byte id and 539 for the 300-byte one. An actor's directory under `--data` is named by its whole name, 73 bytes before the id here, and an OS file system's names stop at 255 bytes, while `RECORD_ID` allows 1024. Finding 59, and the simulated disk takes a name of any length, finding 61 |
| `GET /status` and `GET /status/<app>` as platform | 503 each | The node logged `the authorizer of reports-of-the-nodes could not read what it was asked: MachineError("Malformed { reading: \"a byte\" }")`. Not wired: `docs/NOT-WIRED.md` says only the simulator's shell answers what a status asks of the node, so `temper-serve` sends the ask to its authorizer as if `reports-of-the-nodes` were an actor |

### A second version, and restarts

| Tried | Answered |
|---|---|
| `POST /apps/<id>/bundles` with `shelf-no-rule-v2.qnt` before admission | 422 |
| The same after admission wrote its verdict | 200 |
| The node killed, and started told of the first version again | Its first read, of `hammer`, 503. The next, a `give_back`, 200 |
| The node ended by SIGTERM | it ended |
| The node started told of the second version | `drill` read as before. Three more `renew` 200, the fourth 422 with `A loan is renewed at most three times.`: the second version served |
| `GET $metadata` on that life | 503 |
| Starting the node on a host at load 60-90 | It stopped 5 times before it served: `node: stopped: S3 startup conditional-write probe failed: ... Failed("deadline elapsed")`, once `node: stopped: deadline elapsed`. Finding 62, `user-big-app`'s |
| A second app, `POST /apps/<id2>/bundles` with `shelf-broken.qnt` and then `shelf-fixed.qnt`, with the node told of each refused verdict | 422 each, and its moves 422 |
| The node told of a hash its directory has no verdict on, for the app with records | Each read and move of `plane` 503, and the node logged `the start of ...-Loan-plane failed: recovery-failed` about 500 times for each request. Finding 60 |

## Run 3, at `18c715b1`: the same path, as printed

A first try at `1fd834e6`, main at `11c17197`, stopped where run 1 did: admission said `the proof checker is not the one this release's key names` of all three apps, in 28 to 37 s, and the node's start then stopped 8 times in a row at its bucket probe on a host at load 109 (finding 62). `18c715b1` is main at `b57684ee` with one scenario added and no product code changed, after `user-big-app` moved the checker's key again (finding 64). It ran from 18:41 to 18:50 UTC on `workspace-temper-v2-9` at a load of 99 to 131 on 16 threads, with the node's start up on its first try each time. It is one script, `user-first-time/journey.sh` with `user-first-time/lib.sh`, on the apps in `user-first-time/apps/`, and what it printed is `user-first-time/run3.txt`, whole.

| Tried | Answered |
|---|---|
| `GET /apps`, `GET /apps/<id>` | 404 `undeclared_route` each |
| `POST /apps/<id>/bundles` with `shelf-broken.qnt`, before admission | 503 `admission_unknown` |
| Admission of `shelf-broken.qnt` | `refused dfa10345...: a verdict for every rule: rejected at_most_two_renewals`, exit 1, `rule at_most_two_renewals rejected-false` |
| Admission of `shelf-fixed.qnt`, with `renew` guarded | `refused dce9c5a7...: the evolution check against stored records: it has not landed, so this step can't run`, with `rule at_most_two_renewals proven` |
| Admission of `shelf-no-rule.qnt` | `admitted 445b391d...`, exit 0 |
| A move before any deploy, on a node told of the app | 422 `no_bundle` |
| `POST /apps/<id>/bundles` with `shelf-no-rule.qnt` | 200 `{"bundle":"445b391d...","position":4,"nodes_confirmed":false}` |
| `lend` of `hammer`, and the same key again | 200 `"mark":"recorded"`, then 200 `"mark":"replayed"`, both at position 0 with `"chain_head":""`. Finding 74 |
| `GET Loan('hammer')` | 200, its fields, and a chain head: a read names one where a move's answer names none |
| `renew` three times | 200, 200, then 422 `{"code":"guard","why":"A loan is renewed at most twice.", ... "printed":"(renewals of this < 2)"}` |
| `saw`: `lend`, `give_back`, `renew` | 200, 200, then 409 `wrong_status`: `a record in Out would pass` |
| `GET Loan`, `GET Loan?$top=10` | 503 `{"code":"list_not_served","names":"Loan"}`: records can't be listed |
| `GET Loan/$count` | 404 `undeclared_route` |
| `GET Loan('hammer')/$history` | 200, each move with its action, time and fields |
| `GET $metadata`, `GET openapi.json` | 200 each, and the OpenAPI names a `Loan_list` the node doesn't serve |
| `lend` and `GET` of `Loan('')` | 503 `unavailable` each. Finding 58 |
| `lend` of a 300-byte id | 503 `unknown` after 60 s, with `File name too long (os error 36)` 259 times in the node's log. Finding 59 |
| Admission of `shelf-no-rule-v2.qnt` | `admitted afd3cb44...` |
| `POST /apps/<id>/bundles` with it | 422 `new_version_not_checked_yet`. At `d638a821` the same answered 200. A second version of an app with records can't be deployed today |
| `renew` of `drill`, on the node still told of the first version | 422 `A loan is renewed at most twice.` |
| The node killed and started told of the second version's hash | `drill` read as before. One more `renew` 200, at position 3, and the next 422 with `A loan is renewed at most three times.`: the node runs the second version, which the app's owner was refused, and each answer names `"bundle":"445b391d..."`, the first. Finding 75 |
| The node killed and started again | `hammer`, `saw` and `drill` read as they were, and `give_back` of `hammer` 200 at position 3 |
| `GET /status` as platform | 503 `unavailable`, and the node's log says `the authorizer of reports-of-the-nodes could not read what it was asked`. Not wired, as in run 2 |
| SIGTERM | the node ended within a second |

## After the fix for finding 58, at `4405175b`

`4405175b` is main at `b57684ee` merged again, with the route parsing a record's id where its path enters. On the same disk and bucket as run 3, with the node told of the second version, `user-first-time/retry.sh` printed `user-first-time/retry.txt`:

| Tried | Answered |
|---|---|
| `GET Loan('')`, `POST Loan('')/App.lend`, `GET Loan('')/$history` | 404 `undeclared_route` each, where run 3 had 503 `unavailable` |
| A read and a `lend` of a 1025-byte id | 404 `undeclared_route` each |
| `GET Loan('hammer')`, and `lend` and `GET` of `plane` | 200 each, as before, the `lend` still with `"chain_head":""` |

`what_is_no_id_is_no_outage` was red at `18c715b1` on seed 0, with `a read of an empty id should have been refused with a typed reason, and got 503 {"code":"unavailable"}`, and passed seeds 0, 1 and 2 twice at `4405175b`, and again at `87aae69c`, `b47b0232` and `d888e871` as main was merged in, with `cargo build --workspace` and `cargo fmt --all --check` passing at each. What landed is `1fc686c4`, `d888e871` with main's `a58951e1` merged in, which changes `crates/temper-kernel/src/module_call.rs` and was not run again.

## What `docs/` doesn't tell a person

Each of these a person needs, and found only in a script, a crate or the library.

1. How to write an app: the marked part must be the generator's to the byte, and the generator isn't on main. How to write a rule (`rule(every(...), "...")`) or a guard that refuses with a sentence (`require(..., "...")`), and that an app with a rule can't be admitted today.
2. The flags `temper-serve` needs. `--help` answers `no such flag`, and its usage line names none of them.
3. How to make the bucket. FIRST-RUN prints `make bucket 200` and gives no command.
4. That a move needs an `Idempotency-Key` header, and a body of `{}` when it takes no input.
5. That a node serves only what it was started with: a deploy answers `"nodes_confirmed":false` and the running node keeps the old version until it is started again told of the new hash. FIRST-RUN says so under "What is thin", and a person reads it there only after her second version didn't take.
6. How to list one's apps or records: no route answers either.

## Where a first-time user stands

What works, at `18c715b1`: making a tenant, an issuer and an app; admission refusing an app whose moves break its rule, with the rule named; admitting an app with no rule; deploying it once; moves, with typed refusals that say what would pass (a guard's sentence, a wrong status, a bad input key, a conflict on a repeated key); a repeat of a move answered as a replay; reading a record and its history; `$metadata` and `openapi.json`; and records surviving `kill -9` and restarts on the same disk and bucket.

What doesn't: an app with a rule can't be admitted, even with the rule proven, since the evolution step hasn't landed; a second version of an app with records can't be deployed (`new_version_not_checked_yet`), while a node told of it on its command line serves it anyway (finding 75); records and apps can't be listed; a move's answer names no chain head (finding 74); an empty id read as an outage (finding 58, fixed by this run's push); an id within `RECORD_ID` can't be stored past about 182 bytes, and the node retries it without end (finding 59); a node told of no verdict retries each actor's start hundreds of times (finding 60); `GET /status` isn't wired on a production node; and on a loaded host a node's start often stops at its bucket probe (finding 62).
