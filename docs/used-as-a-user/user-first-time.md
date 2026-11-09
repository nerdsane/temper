# Used as a user: a person's first time

A person with no help, going from nothing to a working app from `docs/FIRST-RUN.md`, `docs/first-run/spec.qnt` and `tools/first-run/run.sh`, and reading code only after something failed. The app is a shelf of tools people borrow: `Loan`, with `lend`, `renew` and `give_back`, and the rule that a loan is renewed at most twice. It is invented for this, and its text is at the end.

All of it ran on `workspace-temper-v2-9`, with real `curl` from another process, a real SeaweedFS in docker (`chrislusf/seaweedfs:latest`, which pulled the digest `docs/FIRST-RUN.md` names), and keys made there for the run and never printed. Findings are numbered as in `docs/DST-FINDINGS.md`.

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

This ran from about 16:55 to 17:40 UTC, when the session was cut off. What each request answered printed to that session and was lost with it, so this part gives what the node's own log kept: each request's status, and what each actor said. Run 3 is the same path on a newer main, as printed, and goes below when it has run.

### Writing the app

`docs/first-run/spec.qnt` is the only app in `docs/`. It says its marked part is "written by the real generator", and no generator is on main (`docs/NOT-WIRED.md`: `temper-bundle`, on branch `work/bundle-tool`), so a person writes that part by hand, copying the notes app's shape. Nothing in `docs/` says how to write a rule or a guard that refuses with a sentence: `rule(...)` and `require(...)` came from reading the library. That is the first of the gaps in `docs/` listed at the end.

| The app given to admission | Admission said |
|---|---|
| The record, its moves and statements, with no generated part | refused, at parse: `GeneratedPartMissing`, line 2 |
| With a generated part a person wrote that is not the generator's to the byte | refused, at parse: `GeneratedPartDiffers`, line 28 |
| `shelf-broken.qnt`: the rule `every(loan_record_rows, one => one.renewals <= 2)`, and `renew` unguarded | refused: `a verdict for every rule: rejected at_most_two_renewals`, with `rule at_most_two_renewals rejected-false` |
| `shelf-fixed.qnt`: the same, with `renew_guard = require(t.renewals < 2, "A loan is renewed at most twice.")` | refused, with `rule at_most_two_renewals proven`: `the evolution check against stored records: it has not landed, so this step can't run`. A new app has no stored records |
| `shelf-no-rule.qnt`: the guard, and no rule | admitted, `46411c69...` |
| `shelf-no-rule-v2.qnt`: renewed at most three times | admitted, `091119d1...` |

So an app refused for a broken rule could be fixed, and the fixed rule was proven, but no app with a rule can be admitted: the gate stops at a step that hasn't landed. The app served from here on has the guard and no rule.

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
| `Loan('<id>')/App.lend` with ids of 150, 180, 255 and 300 bytes | 200 and 200, then no answer within curl's 120 s for the 255- and 300-byte ids | The node logged `the store gave up on ...: File name too long (os error 36)` 270 times for the 255-byte id and 539 for the 300-byte one. An actor's directory under `--data` is named by its whole name, 73 bytes before the id here, and a real disk's names stop at 255 bytes, while `RECORD_ID` allows 1024. Finding 59, and the simulated disk takes a name of any length, finding 61 |
| `GET /status` and `GET /status/<app>` as platform | 503 each | The node logged `the door of reports-of-the-nodes could not read what it was asked: MachineError("Malformed { reading: \"a byte\" }")`. Not wired: `docs/NOT-WIRED.md` says only the simulator's shell answers what a status asks of the node, so `temper-serve` sends the ask to its door as if `reports-of-the-nodes` were an actor |

### A second version, and restarts

| Tried | Answered |
|---|---|
| `POST /apps/<id>/bundles` with `shelf-no-rule-v2.qnt` before admission | 422 |
| The same after admission wrote its verdict | 200 |
| The node killed, and started told of the first version again | Its first read, of `hammer`, 503. The next, a `give_back`, 200 |
| The node ended by SIGTERM | it ended |
| The node started told of the second version | `drill` read as before. Three more `renew` 200, the fourth 422 with `A loan is renewed at most three times.`: the second version served |
| `GET $metadata` on that life | 503 |
| Starting the node on a host at load 60-90 | It stopped 5 times before it served: `node: stopped: S3 startup conditional-write probe failed: ... Failed("deadline elapsed")`, once `node: stopped: deadline elapsed` |
| A second app, `POST /apps/<id2>/bundles` with `shelf-broken.qnt` and then `shelf-fixed.qnt`, with the node told of each refused verdict | 422 each, and its moves 422 |
| The node told of a hash its directory has no verdict on, for the app with records | Each read and move of `plane` 503, and the node logged `the start of ...-Loan-plane failed: recovery-failed` about 500 times for each request. Finding 60 |

## What `docs/` doesn't tell a person

Each of these a person needs, and found only in a script, a crate or the library.

1. How to write an app: the marked part must be the generator's to the byte, and the generator isn't on main. How to write a rule (`rule(every(...), "...")`) or a guard that refuses with a sentence (`require(..., "...")`), and that an app with a rule can't be admitted today.
2. The flags `temper-serve` needs. `--help` answers `no such flag`, and its usage line names none of them.
3. How to make the bucket. FIRST-RUN prints `make bucket 200` and gives no command.
4. That a move needs an `Idempotency-Key` header, and a body of `{}` when it takes no input.
5. That a node serves only what it was started with: a deploy answers `"nodes_confirmed":false` and the running node keeps the old version until it is started again told of the new hash. FIRST-RUN says so under "What is thin", and a person reads it there only after her second version didn't take.
6. How to list one's apps or records: no route answers either.
