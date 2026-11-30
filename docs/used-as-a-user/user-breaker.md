# user-breaker: Temper used by someone whose machines and network are bad

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

One agent, using Temper as a person would, learning from `docs/FIRST-RUN.md`, `docs/first-run/spec.qnt` and `tools/first-run/run.sh`, and reading code only once something had failed, to say why. Everything below is HTTP over TCP from a separate process to a running `temper-serve`, on a SeaweedFS bucket in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`), the host's disk and the built admission with its pinned tools. Keys were made for the run, in files, and never printed. The apps are invented: `tally` (a counter whose `bump` adds exactly one, so "done twice" shows as a number) and `seat` (a seat only one person can book). Their text, and the driver that made every request below, are in `user-breaker/`.

Findings are numbered as in `docs/DST-FINDINGS.md`.

## Where and on what

| | |
|---|---|
| First run | `workspace-temper-v2-2`, load 40 to 100 on 16 threads, at 1aaa8c75 and d638a821, cut off by an outage. Only the first two rows of the next table are from it |
| This run | `workspace-temper-v2-4`, load 80 to 110 on 16 threads, 9 November about 18:30 to 21:00 UTC |
| Binaries | `target/debug/temper-serve` and `temper-admission` built once at 8fafb5b8. Their code is main's b57684ea: what main had added past 8fafb5b8 by then touched only `temper-sim` and `temper-scenarios` |
| Then | Main moved by about 5,000 lines of `crates/` past b57684ea while this ran. Three of the rows below ran again at f417f8ad, in "Again, on newest main"; the rest did not |

## Getting started, as a person

| Tried | Answer | Commit |
|---|---|---|
| `temper-admission --bundle docs/first-run/spec.qnt --store <dir>`, tools as `run.sh` sets them | `admission: will not run: the proof checker is not the one this release's key names`, of every bundle. **Finding 57**, fixed | 1aaa8c75 |
| The same, after the fix | `admission: admitted b9a553982cc3...`, verdict `1-1-5-0-3.verdict` | 6207b3e8 |
| `temper-admission --bundle tally.full.qnt --store <the app's store>` | the same refusal again, in 52 s: two branches had each named their checker `small-checker-5`. **Finding 64**, found at the same time by `user-big-app`; my fix (8fafb5b8) was its four lines to the byte | 11c17197 |
| The same, after the fix | `admitted 2990a887...` (tally) and `admitted 742a0655...` (seat), 18 s each, verdict `1-1-6-0-3.verdict` | 8fafb5b8 |
| Writing the app's generated part | `docs/FIRST-RUN.md` doesn't say how. `checks/authoring-pilot/fill.rs`, compiled by hand against the target directory as `docs/AUTHORING-PILOT.md` describes, wrote it: `moves=4 moves_with_modules=0 rules=0` | 8fafb5b8 |
| `POST /tenants`, issuers, `POST /apps` twice, `POST /apps/<id>/bundles` for each | 200 each, `"nodes_confirmed":false`, as `docs/FIRST-RUN.md` says | 8fafb5b8 |
| Starting a node on a fresh bucket, and every restart after | a start stopped 0 to 8 times before one held: `node: stopped: S3 startup conditional-write probe failed: Create was told Failed("deadline elapsed")`, the same of `Duplicate`, `Replace` and `Stale`, and `could not establish the node lease`. **Finding 62**. My driver starts it again, as a supervisor would, up to 30 times | 8fafb5b8 |

## Bad machines and a bad network

All at 8fafb5b8. Each bump below carries its own key and is retried with that key until it is answered 200, so "acked" counts keys answered, and the record's `count` says whether anything was lost or done twice.

| What I did | What the client saw | Lost? | Twice? |
|---|---|---|---|
| The same key, three times in a row (`e_idem.py`) | 200 `recorded`, then 200 `replayed` twice, one position | no | no: count +1 |
| The same new key, 16 at once, three rounds, and a first move 16 at once (`e_same.py`) | each round 1 `recorded` and 15 `replayed`, all one position | no | no: count +1 a round |
| The same key with another body, or another move | 409 `key_conflict`, "another idempotency key would pass" | | no |
| Another person (cal) with a key ann had used | 409 `key_conflict`: keys aren't kept apart per caller, and nothing of ann's was replayed to cal | | no |
| No key, or an empty one | 400 `no_idempotency_key` | | |
| A key of 300 bytes, of 8 KB | 400 `no_idempotency_key`, though one was sent. **Finding 80**. 64 KB: 431 `head_past_its_limit` | | |
| 8 writers, 25 bumps each, one record (`e_conc.py`) | 200 acked in 14.1 s, p50 466 ms, max 1,476 ms, no other answer | no: count 200 | no: positions 1 to 200, each once |
| 12 people book one seat at once | one 200; 11 × 409 `wrong_status`, "a record in Free would pass" | | no: holder `h1`, `bookings` 1 |
| `kill -9` four times, 1 to 6 s apart, under 6 writers × 20 bumps (`e_kill.py`) | 24 calls in flight: `RemoteDisconnected`. 935 tries while down: connection refused. Down 26, 8.5, 4.3 and 17 s, mostly the start stopping (finding 62) | no: count 120 = 120 acked | no: 120 distinct positions. All 120 keys sent again: each repeated its first answer, count stayed 120 |
| The bucket `docker pause`d for 20 s under 6 writers and a reader (`e_pause.py`) | the node stopped itself 7.8 s in: `node: stopped: lease expired`. The calls in flight hung up to 7.5 s, then `RemoteDisconnected`; after that, connection refused. On `docker unpause` nothing came back by itself: I started it again | no: count 104 = 104 acked | no |
| SIGTERM under 4 writers (`e_term.py`) | the process ended in 0.1 s, as under `kill -9`: the 3 or 4 calls in flight were closed with no answer. Nothing drains. One restart after it stopped 8 times in a row (finding 62) | no: count 7 = 7 acked | no |
| A second process with the same `--node` and `--data` while the first ran | the first stopped (`node: stopped: could not establish the node lease`) and the second served positions 8, 9, 10 | no: count 10 | no |
| `kill -9`, the data directory deleted, a start (`e_lost.py`) | back in 1.6 s; the read had count 21, from the bucket; the last bump's key and the first's each replayed their own position | no | no |
| The machine lost: `kill -9`, and a node numbered 3 on another disk, same bucket and port (`e_move.py`) | up 9.3 s later; position 5 read back, the first key replayed position 1, a new bump took 6, and node 1, back, read 6 | no | no |
| A second node, `--node 2`, its own disk, while node 1 ran (`e_two.py`) | it never listened. Its lives stopped on the probe's deadline or on `could not establish the node lease`, or waited with no line for over 3 minutes: its start asks the cluster's log, which node 1 holds, and one node with no Messaging can ask no other. `docs/FIRST-RUN.md` says one node; this is what a second answers | | |
| `--data` an 8 MB tmpfs, the production binary in docker (`e_disk.py`), records opened with 32 KB labels | 73 answered 200; the 74th waited 60 s for 503 `unknown`, with `node: the store gave up on <actor>: disk I/O error` again and again. Then: a bump on a record already held 200, its retry `replayed`, reads 200, a new small record 503 `unknown` after 60 s | no: on an emptied disk all 73 read back (`e_which.py`, two passes; a pass just after the restart had 3 not 200, what they said not kept) | no: the retry replayed |
| The client sends a bump and closes before reading (`e_wire.py`) | done, once; the retry replayed it. The same with a RST | no | no |
| A body cut short and half-closed; 40 bytes of a header and then nothing; headers and then no body | closed with nothing written, the last two at 30.0 s. Nothing was done | | |
| 1,024 connections that send nothing (`e_idle.py`) | every other caller reset or hung up on, with no answer, for 30 s; 1,023 shut no one out. **Finding 79** | | |
| Two pipelined GETs; a chunked body; HEAD, OPTIONS, PUT, DELETE, PATCH, TRACE, BREW; a TLS hello; HTTP/1.0 with no Host | one answer, `connection: close`; 400 `malformed_request`; 404 `undeclared_route` each; nothing, closed; 400 | | |
| Labels of 0.1, 1 and 2 MB (`e_bad.py`) | 200 in 1.1, 7.3 and 17 s (a debug build at load 100), read back in 0.4, 3.0 and 5.6 s. 3 MB through curl (`e_body.sh`): 200 in 28 to 33 s. Three 2 MB at once (`e_stall.py`): other callers' median went from 86 to 94 ms | | |
| 5 and 20 MB, past `REQUEST_BODY`'s 4 MB | curl with its `Expect: 100-continue`: 413 `body_past_its_limit` at once. Without it: once 413, once `curl: (55) Send failure: Broken pipe` with no status, since the node answers and closes before the rest arrives. Python's `http.client`: `BrokenPipeError` every time | | |
| Malformed JSON: empty, not JSON, truncated, an array, null, a bare number, a duplicate key, bad UTF-8, a NUL, trailing bytes, a BOM, 100,000 deep | 400 `malformed_body` each, in 1 to 101 ms, and the node stayed up | | |
| A float for an int; a string for one | `malformed_body`; `bad_input` naming `amount`, `wrong_type` | | |
| `add` of 2^63, then of 10^38 | 200 each: the count read back as `100000000000000000027670116110564327423`. An int has no width short of `DECIMAL_DIGITS`' 4,096 characters, so a client that reads JSON numbers as doubles loses digits past 2^53 | | |
| Ids: `''`; 300 bytes; 5,000 bytes; 70 KB | 503 `unavailable` (finding 58); 503 `unknown` after 60 s (finding 59); 503 `unavailable` in 100 ms, past `RECORD_ID`'s 1,024 (finding 58); 431 | | |
| Ids with a quote, slash, space, dot, `é` or NUL; with a dash | 404 `undeclared_route`; 200 | | |
| Credentials (`e_rest.py`): claims changed under the old signature; `alg: none`; expired an hour and 30 s ago; good for a year; `bearer` in lower case; garbage, Basic, a cut signature, 30 KB | 401 `bad_signature`, `bad_signature`; 401 `expired`, `expired`; 200; 200; 401 `malformed` each | | |

## Again, on newest main

`temper-serve` and `temper-admission` built at f417f8ad, the commit that pushed the rows above, on `workspace-temper-v2-4`, 9 November about 21:10 to 21:40 UTC.

| What I did | What the client saw | Lost? | Twice? |
|---|---|---|---|
| The node at f417f8ad on the bucket and disk 8fafb5b8 wrote | two lives stopped on `node: a handler of cluster-platform failed: Malformed { reading: "a byte" }`; a third wrote that line 614 times and neither listened nor stopped. **Finding 84** | | |
| A new bucket: tenants, apps, admission (`1-1-6-0-4`, 16 to 20 s), bundles | 200 each, and now `"nodes_confirmed":true`; the first start held | | |
| `e_idem.py` again | as above, finding 80 still: 300 bytes and 8 KB answer `no_idempotency_key`; 16 at once with one key, one position, count +1 | no | no |
| `e_idle.py` again | 1,023 silent connections shut no one out; 1,024 and 1,100 reset every other caller for 30 s. Finding 79 still | | |
| `e_kill.py`, `kill -9` four times under 6 writers × 20 bumps | 24 in flight `RemoteDisconnected`; each start held at once, down 2.0 to 3.1 s | no: count 120 = 120 acked | no: 120 distinct positions, all 120 keys replayed their answers |

## What doesn't exist yet, tried

| Asked | Answered |
|---|---|
| `GET .../tdata/Tally`, `?$top=5` | 503 `list_not_served` |
| `GET ...?$filter=count gt 0` | 400 `undeclared_index` |
| `$offered`, `$commits` | 503 `not_served_yet` |
| `GET /apps`, `GET /apps/<id>`, `GET /`, `/health`, `/healthz`, `$openapi`, `$client` | 404 `undeclared_route`. `openapi.json`, `$sheet`, `$metadata` and `$history` answer 200 |
| `GET /status`, `/status/<app>` as a person | 403 `not_allowed` |
| A polite stop | none: SIGTERM ends the process at once |
| Something to bring a node back | none: a node stops itself on a lease it can't keep and on a slow start, and stays stopped until someone starts it |
| A second live node | none, as above |

## What `docs/` didn't tell me

How to write an app's generated part; how to make the bucket; that a move needs an `Idempotency-Key` of at most 255 bytes (only `run.sh` sends one); that a body may be 4 MB; that a node's start can stop on a busy machine and has to be tried again; that a node stops itself when its bucket is gone for about 8 s; and that SIGTERM drops what is in flight.

## What works for a user today

On one node: a move retried with its key is done once, whether retried in turn, 16 at once, across `kill -9`, a bucket's pause, SIGTERM, a lost data directory, a full disk or a new machine; concurrent writers lose nothing; one of 12 books a seat; a bad body, credential or header is refused with a typed answer and the node stays up. What a bad machine costs a user is waiting, and a closed connection where an answer could have been: findings 62 and 79. What an upgrade costs is the bucket: finding 84.

## The apps and the driver

`user-breaker/apps/tally.qnt` and `user-breaker/apps/seat.qnt`, before the generator writes their marked parts. The driver is `user-breaker/ub.py`, with one script per row above; `prep.sh` builds the generator, makes the bucket and the apps, and runs admission.
