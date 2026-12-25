# The Postgres store

**State of this page.** It describes the Postgres store as merged by the six merges of November 9 and 10, 2026. The work was split into pieces A to I: A the store interface, B the test runner, C the store crate, D the contract tests, E the choice of store at startup, F the store tests on Postgres, G the reply times, H the bank on Postgres, I this page. "The plan" below means the planning page the pieces were built from, which is not in this repository. Every result names the commit it was measured on and the report it came from. The reports are by the pieces' own agents, and the orchestrator (the session that ran the pieces) checked each against its raw files. Where this page says the orchestrator ran something, it did that on `ce4382a`, the merge of F and H on `main` at `450cc3e`. This page's author read the reports and the code, not the raw files.

temperd saves everything through one interface, `ObjectStore`. Two things implement it: the S3 store (`Bucket`, in `crates/s3`), and the Postgres store (`PostgresStore`, in `crates/postgres`). The trait is described in `docs/ownership.md`. A deployment picks one at startup. S3 is the default. The ownership, storage, timers and messaging layers do not know which one they have.

Terms used here:

| Term | Meaning |
| --- | --- |
| **Store** | What carries out temperd's four operations on saved objects: write, read, list, delete. |
| **Object** | One named piece of saved state: a key and its bytes. |
| **ETag** | A fingerprint of an object's bytes. The Postgres store computes it as the SHA-256 in hex. "Unchanged since I read it" means "the ETag is still the one I saw". |
| **Primary, replica** | The primary is the Postgres server that takes writes. A replica receives a copy of every change and can take over if the primary dies. |
| **Failover** | A replica taking over as primary. |
| **Commit setting** | Postgres's `synchronous_commit`. It decides how far a write must get before Postgres answers "stored". This page uses three values: `off`, `local` and `on`. |
| **p99** | The time within which 99 of 100 requests finish. |
| **LocalStack** | A container that imitates S3, which temperd's tests run against. It is not evidence about AWS. |
| **Patroni** | The tool that picks which Postgres server is primary at the upstream team and runs failovers. |
| **Vacuum** | The background Postgres job that removes old versions of changed or deleted rows. |
| **Formal model** | A Quint file in `models/`. "Model" on this page always means one of these. The Postgres work adds none and changes none. |

## Design

### The decision the code assumes

**Two choices below were the orchestrator's assumptions while the work was built, and the owner agreed to both on November 10, 2026:** the client library, `tokio-postgres`, and `local` as the default commit setting. Both are reversible: the library is used only inside `crates/postgres`, and the setting is one flag.

**Postgres is assumed to keep every write it has answered "stored", as S3 does.** This is a decision of the owner, made on November 9, 2026: "we can assume postgres gives us the same level of durablity as S3. No need to worry about replicas and losing unreplicated data". The code relies on it and nothing checks it. temperd's cores, simulator and formal models already take the same promise from S3 for granted, and the Postgres store is built so that, if the promise holds, it is the store they already describe.

What the assumption covers, and what it does not, depends on the commit setting:

| Setting | A crash of the Postgres server | A failover to a replica |
| --- | --- | --- |
| `on` | Loses nothing answered. | Loses nothing answered, with one narrow exception below. |
| `local` (the default) | Loses nothing answered. | Loses what the replica had not yet received. This is the case the owner set aside. |
| `off` | Loses answered writes that were not yet flushed. Postgres's documentation bounds that at three times `wal_writer_delay`, 600 ms at its default. | Loses those, and what the replica had not received. |

These rows come from Postgres's documentation and from the planning page's tests on a test machine (that page is not in this repository). Nothing in this repository tests them. `off` breaks the assumption in a plain crash with no replica involved, so it is a second assumption, and the owner has not made it. It is a flag value so that it can be measured, not a recommendation.

The narrow exception at `on`: a write waiting for the replica is already committed on the primary. If the wait is cancelled, Postgres answers success with a warning, and the replica may not have the write. The crate maps that warning to "failed", which is "outcome unknown" to the layers above. A one-server container cannot produce the warning, so that mapping is a unit test (`crates/postgres/src/lib.rs`) and was not tried against a real server.

If the assumption fails, temperd does not notice. A node carries on from memory and writes its next file after a gap. A restore stops at the first gap, so every write since the loss is gone with no error at any point, and if the lost writes include a change of owner, two nodes can have answered for one actor at one epoch. Nothing here detects that.

A second assumption sits beside it: **one primary at a time.** If a failover goes wrong and the old primary keeps taking writes, there are two stores. Postgres does not prevent that. At the upstream team, Patroni decides which server is primary and is meant to stop the old one first. temperd relies on it and tests nothing about it.

### The table

One table, `objects`, holds every object. `key` sorts by bytes, as S3's keys do, and the `CHECK` is S3's 1,024-byte key limit. The planning page's earlier port of the contract scripts found that Postgres's default sorting returned keys in a different order, and that it accepted a key over the limit.

```sql
CREATE TABLE objects (
  key text COLLATE "C" PRIMARY KEY CHECK (octet_length(key) <= 1024),
  etag text NOT NULL,
  bytes bytea NOT NULL
);
ALTER TABLE objects ALTER COLUMN bytes SET STORAGE EXTERNAL; -- big values uncompressed
```

`PostgresStore::create_table` creates the table if it is missing, under an advisory lock (a lock Postgres keeps for the program, not for a row) so that nodes starting together do not race, and leaves an existing table alone. Startup calls it every time a node starts. The test runner (`scripts/postgres_tests.py`) does not create it.

### The five statements

Each store operation is one statement, and write has two, one for each condition. Each runs alone: no transaction spans two calls. One operation is one indivisible step, which is how the formal models and the simulator already treat the store. Postgres carries out a single statement in full or not at all, and the primary key allows one row per key.

| Operation | Statement | Answers |
| --- | --- | --- |
| Write, key absent | `INSERT ... ON CONFLICT DO NOTHING`, guarded by the checksum | stored, conflict, bad checksum |
| Write, unchanged since read | `UPDATE ... WHERE key = $1 AND etag = $4`, guarded by the checksum | stored, conflict, bad checksum |
| Read | `SELECT etag, bytes ... WHERE key = $1` | found, missing |
| List | `SELECT key ... WHERE starts_with(key, $1) AND key > $2 ORDER BY key LIMIT 1000` | one page of up to 1,000 keys, in byte order |
| Delete | `DELETE ... WHERE key = $1` | deleted |

The two writes always return one row that tells the three outcomes apart. A row with nothing stored and a good checksum means "conflict". For a replace that covers a stale ETag and a missing key alike, which is what the simulated store answers for both. The exact text is in `crates/postgres/src/sql.rs`, which is the source of truth. A checksum is optional: with none given, the check passes.

Two replaces from the same ETag cannot both win. The second waits for the first one's row lock, then Postgres checks its condition again against the changed row and updates nothing. That is Postgres's behaviour at its default isolation level.

Why the answers are a subset of S3's. S3 sometimes answers "contended" (HTTP 409) to concurrent requests. Postgres never does, because it makes the second writer wait. temperd therefore never gets an answer from Postgres that it does not already handle from S3.

Reads go to the same server that takes the writes, so a read sees the latest answered write. Reading from a replica would break that, and the store holds one connection target.

### Failures

Every failure maps to "failed": a dropped connection, a timeout, a database error. That is the answer the layers above already treat as "outcome unknown". The simulator already injects its equivalents:

| Simulator failure | What it stands for on Postgres |
| --- | --- |
| A write is applied and its answer is lost | A connection dying during a write. |
| A request is refused or never applied | Too many connections, failed statements, the stretch of a failover with no primary. |
| An answer arrives after the request limit | A lock queue, a stuck wait for the replica, maintenance. |

The crate's own request limit (`limit_ms`) is 2 s for a request that carries no file, and 2 s plus 1 ms for each 4 KiB for a write, Storage's rule. For a read it is the same rule applied to the largest file Storage allows, set with `with_largest_file` (default 256 MiB). The limit counts from the call and includes any wait for a free connection. A connection on which a request timed out, dropped or was refused is closed and not reused. A key over 1,024 bytes is refused before anything is sent, as S3 refuses it.

The simulator never runs the SQL. The contract scripts tie the two together by running the same operations on the simulated store, the S3 store and the Postgres store and comparing the answers.

### Flags and the constructor

The Postgres store is made by one constructor that takes a database URL and the commit setting. The crate sets the commit setting on each connection it opens, so no server configuration changes. The pool has a fixed number of connections, `CONNECTIONS`, which is 8 and is to be tuned. Every connection asks for a server that takes writes. **Connections are not encrypted**: the crate has no TLS (transport encryption) library. `target()` gives the host and port for messages, never the password, `commit()` the setting, and `session_commit()` reads it back from a live session.

The two example apps, `apps/bank` and `apps/bank-actor` (removed from temper-v2's vendored copy on 1 December 2026), take three flags:

| Flag | Values | Default |
| --- | --- | --- |
| `--store` | `s3`, `postgres` | `s3` |
| `--postgres-url` | a Postgres URL | none; required with `--store postgres` |
| `--postgres-commit` | `local`, `on`, `off` | `local` |

An unknown value for `--store` or `--postgres-commit` is refused at startup, and so is `--store postgres` with no URL, and either Postgres flag given with `--store s3`. A Postgres that does not answer fails startup within 10 s (`STARTUP_LIMIT`), with an error that names the host and the cause. A Postgres node needs no bucket and no AWS settings. The code is `crates/runtime/src/store_choice.rs`. With one server and no replica, as in every test here, `on` behaves as `local` does.

## What a deployment needs

- A Postgres 16 database, and a user that can create the `objects` table. One primary takes every write, and there is one log for everything. S3's per-prefix growth has no equivalent here. Past the primary's limit the answer is several databases, which temperd has no support for.
- Deleting old files. Nothing deletes old epochs today. On S3 that costs a little money. In Postgres the table grows without limit and the vacuum job must keep up. **Deleting old epochs has to be in place before production, and it is not in this batch.** It changes how Storage behaves, so it starts with a formal model.
- A big snapshot goes through the same log as every lease renewal and can slow small writes down. Moving big values out to S3 is not built.
- A failover stops writes while it happens. A stop longer than the 10 s lease stops every node, as any long loss of the store does today.
- If the cluster is shared, its owners must agree to `local` for temperd's user. A commit setting can be set per database user. the upstream team's Postgres platform waits for a replica by default, which corresponds to `on`.

## How to run

Everything that needs Postgres is outside the gate (`scripts/check_fast.py`), as the LocalStack tests are, because it needs a container. Nothing runs these unless someone does.

You need Docker, and the environment from `AGENTS.md`:

```sh
ulimit -Sn 524288     # the real-thread tests open many files
```

**Tests against Postgres.** `scripts/postgres_tests.py` starts a Postgres 16 container with a unique name, published on 127.0.0.1 only, sets `TEMPERD_POSTGRES_URL`, runs the named test files one at a time and removes the container, also after a failure or an interruption. It reads each test's own result line, not an exit code. Its flags are in `scripts/postgres_tests.py --help`. `scripts/postgres_tests.py --smoke` starts a container, connects once and removes it.

**Store tests on Postgres.** The four LocalStack test files, run against Postgres, one test at a time (the flag may be repeated):

```sh
scripts/postgres_tests.py --prefix pg-NAME- --test localstack --test localstack_faults --test localstack_size --test localstack_load --out DIR
```

The shared support code (`crates/runtime/tests/localstack_support/mod.rs`) uses Postgres when `TEMPERD_POSTGRES_URL` is set at build time, which the runner does, and LocalStack otherwise. The same four files on LocalStack still run as `AGENTS.md` says. A test that does not apply to Postgres prints `NOT CARRIED OVER`, `ONE CHECK NOT CARRIED OVER` or `POSTGRES ONLY` with its reason, and the runner counts it as passed, so count those lines in the logs.

**Contract tests.** The commands are in `docs/storage.md`, "The store contract".

**The bank on Postgres.** `apps/bank-actor/run_e2e.py` takes `--store s3|postgres` (default `s3`), `--postgres-url` and `--postgres-commit local|on|off`. For a Postgres URL it uses the flag, else `TEMPERD_POSTGRES_URL`, else it starts its own Postgres 16 container on 127.0.0.1 and removes it. It needs `psql` on the host.

```sh
python3 -I apps/bank-actor/run_e2e.py --store postgres --seed N
python3 -I apps/bank-actor/run_e2e.py --store postgres --sabotage double-credit|no-timer|wipe-bucket   # each must fail
```

On Postgres, `wipe-bucket` is `DELETE FROM objects`: the whole table, leases included. On S3 it keeps the leases.

**A node on Postgres by hand.** Start a Postgres, then give an example app `--store postgres --postgres-url URL`. The app creates the table if it is missing.

**Reply times.** The workload is the "no timer" row of `docs/timers.md`, run on a store that can be Postgres. Run it in a release build, with nothing else on the machine.

Tests that use real time need the machine to themselves, as everywhere in this repository.

## Results

Each section below names the commit it was measured on and the report it comes from.

### Contract tests on three stores

The same scripts run on the simulated store, the S3 adapter over a loopback server, and Postgres. Commands, controls, the results (11 of 11 on Postgres at `0350bae`) and the places where the scripts differ from the plan are in `docs/storage.md`, "The store contract". They are not repeated here. What they leave out: two writers at once, a failing or slow server, and more than one server.

The crate's own tests (`crates/postgres/tests/`: `statements.rs`, `faults.rs`, `surface.rs`) cover the statements, the 32-writer races, a stopped and a paused server, and the commit setting read back. This page records no result for them, and neither does `docs/storage.md`. Their results are in the reports of the pieces that ran them, not here.

### Store tests on Postgres

Source: F's report, and the orchestrator's runs on `ce4382a` below. F measured on `fd22410` (a commit on F's branch, before it was merged with `main` at `450cc3e` as `725954e`; F ran nothing on `725954e` itself, and `main` adds only E's two-line test fix and D's contract tests, which F's files don't use). Postgres 16 in a container on one machine, commit setting `local`, one test at a time.

- **Postgres:** the four files hold 69 test runs, and 69 of 69 passed in each of three runs one after another.
- **LocalStack:** 69 of 69 in one run on `fd22410`, and in one on `5cf49de`.
- **The 69** are the 66 that `main` runs against LocalStack plus three new tests. Of the 66, **58 carry over** (55 whole, 3 with one check skipped) and passed all three times, and **8 do not** (below).
- **Faults:** a pause or connection loss shorter than the lease leaves the node serving, a longer one stops it, and a restart loses nothing. All passed in all three runs, and the restarts read back 297 or 298 answered writes with none missing.
- **Skips:** each prints its marker and reason. No `#[ignore]` was added.

A test may be off the Postgres list only for an answer only S3 gives, or a fault that can only be made below the store.

| Test | Why it does not carry over |
| --- | --- |
| `an_upload_survives_a_conditional_request_conflict`, `a_renewal_survives_a_conditional_request_conflict`, `a_claim_survives_a_conditional_request_conflict`, `a_409_on_a_timer_entry_lands_on_the_retry_and_the_timer_fires_after_a_restart`, `a_409_that_does_not_end_fails_the_run_at_the_entry_limit`, `a_409_on_a_handoff_is_reported` (6) | S3 sometimes answers 409 to two requests at one key at once. Postgres makes the second writer wait, so it never gives that answer. F inferred this from the plan and from reading the SQL: no run had a reason to send a 409. |
| `errors_map_to_responses_with_one_attempt_each` | It checks what the S3 adapter makes of S3's own HTTP statuses. |
| `control_racing_writes_with_no_conditions_have_many_winners` | Its fault is a write with its condition taken off. An `Operation` has no write without a condition, so that can only be done below the store. D's contract control, which takes the tag check out of the SQL, asks the same question on Postgres. |

Three tests run with one check skipped:

| Test | Check skipped | What runs instead |
| --- | --- | --- |
| `etags_are_the_same_quoted_string_from_a_write_and_a_read` | That the tag is quoted, as S3 writes it. The Postgres store's tag is bare hex. | The rest: the write's tag is the read's tag, it works as a condition, the same bytes give the same tag, and a wrong tag is refused. |
| `storage_a_reply_waits_for_its_upload_and_the_file_decodes` | That each file's tag is quoted. | The rest. |
| `checksums_refuse_wrong_bytes_and_store_nothing` | That a conditional write with a bad checksum answers `Conflict`, as S3 does. | It asserts `Failed`, which the simulated store answers (`crates/dst/src/bucket.rs`), and that the object is unchanged. |

F also changed what one test checks. In `an_actor_name_past_the_key_limit_is_reported`, a read of a key past 1,024 bytes answers `Failed` on Postgres where LocalStack answers `Missing`. The test used to panic on `Failed`. It now prints the read and asserts it is not `Found`, which holds on both. The test's own question, whether the node goes on, is unchanged and passes on both.

**The kill test.** `a_killed_postgres_keeps_every_write_it_answered_stored` kills Postgres and starts it again while 8 writers run at `local`, then reads back every write that was answered "stored". It found none missing in each of three runs (21,493, 21,802 and 23,389 writes answered stored). Its control, `control_the_kill_check_sees_a_row_taken_away`, deletes one row, and the check reported exactly that row each time (`kill/1/1359`, `kill/0/1372`, `kill/2/1404`). This checks the crate: it answers "stored" only once Postgres has committed, after a kill of the server process and a restart. It says nothing about a failover or a lost disk. On LocalStack both tests print `POSTGRES ONLY` and do nothing.

**Failing without the change.** `an_upload_that_landed_and_lost_its_answer_still_gets_its_ok` was run with the wrapper's `lose_answer` switched off. It went red at its own check, `no upload landed with its answer lost`, on `be95dc6` plus uncommitted changes (F's `ls-red-lost-off/`). The file was restored.

**Load.** The repository asks for a load average of 6 or less in real-time runs. The 1-minute load at the start and end of F's runs was 4.56 to 6.94 (first Postgres run), 6.94 to 7.27 (second), 7.27 to 6.37 (third) and 6.37 to 5.93 (LocalStack), so these runs were taken at 4.6 to 7.3, above 6 in part. F took no readings during the runs, and says some of the load is its own builds between files. The orchestrator's runs on `ce4382a` below saw the same: on two machines running nothing else of this work, the load went from 2.25 and 0.78 at the start to 7.76 and 8.31 at the end, because the last test files load the machine themselves. So the 4.6 to 7.3 in F's runs is in the range these tests produce alone. That is what two runs showed, not proof of where F's load came from. A pass at that load is a pass, but a time taken at that load would not be evidence, and these runs record none.

**Run by the orchestrator on `ce4382a`** (F's `725954e` and H's `490e099` merged on `main` at `450cc3e`), with cargo 1.99.1, each under the lock that keeps timed runs apart, on two machines running nothing else of this work. The counts are from the raw files. Same four files, one test at a time, Postgres 16 in a container, `local`. Next to F's runs, not in place of them.

| Machine | Store | Result | 1-minute load at start / end |
| --- | --- | --- | --- |
| worker 01 | Postgres | 69 of 69. 8 print `NOT CARRIED OVER`, 3 print `ONE CHECK NOT CARRIED OVER`. | 2.25 / 7.76 |
| worker 02 | Postgres | 69 of 69. 8 and 3 again. | 0.78 / 8.31 |
| worker 01 | LocalStack (`scripts/localstack_tests.py`, the same four files) | 69 of 69. The two kill tests print `POSTGRES ONLY`. | 7.76 / 7.25 |

The kill test on `ce4382a`: 24,610 writes answered stored on worker 01 and 24,911 on worker 02, every one read back, none missing. The control took away `kill/2/1709` and `kill/0/1723`, and the check reported exactly that row each time. The LocalStack run began at 7.76, straight after the Postgres run on the same machine.

**Commands.** `scripts/postgres_tests.py --prefix pg-f-pg- --test localstack --test localstack_faults --test localstack_size --test localstack_load`, three times; `scripts/localstack_tests.py --name pg-f-ls-ev1 --port 0 --test localstack --test localstack_faults --test localstack_size --test localstack_load` once.

**A finding about the store: deleting a large object outlasts its limit.** Emptying the table before a test, a delete of `actors/large/e1/3` and of `actors/large/e2/1.snapshot` (written by the 240 MiB tests) answered `Failed("... no answer within 2000 ms")`. The next try answered `Deleted`. F saw this in four of its runs. So the delete took longer than the store's 2 s limit for a request with no file, and Postgres seems to have finished it after the store gave up (inferred: F saw only the next try answer `Deleted`). Nothing in temperd deletes large objects today. Deleting old epochs, which has to come before production, would. The tests' support retries up to 30 times. The store's delete limit is not changed. In the orchestrator's three runs on `ce4382a` no delete printed "no answer within" in the runner's output, so they did not repeat the observation. That is not evidence it is gone: the support retries, and the orchestrator did not read each test's log for retries. The owner's answer on November 10, 2026: the limit stays as it is, because 240 MiB is not a realistic size for the workloads the owner has in mind.

What F did not run: the commit settings `on` and `off`, LocalStack three times in a row, planted bugs for these tests, the gate, and the evidence runs on `725954e`. How the new wrapper differs from the old HTTP proxy on LocalStack (a write in flight at a cut always lands, `took_ms` includes the client's own time, the log records `Failed` as status 500) changes what the LocalStack tests exercise, not their assertions.

### The bank on Postgres

Source: H's report, and the orchestrator's runs on `ce4382a` below. H measured on `490e099` (H's two commits merged with E's `4b7b378`), release build, each run under the lock that keeps timed runs apart, Postgres 16 in a container the script started on 127.0.0.1, commit setting `local`. H built with cargo 1.99.1; the repository's minimum is 1.92 (`rust-version` in `Cargo.toml`), and every machine used in this work, the gates included, has 1.99.1.

- **Three seeds pass on Postgres** with all 10 checks (VERDICT: PASS). Seed 1 first ran at a load of 6.96 and so is not evidence. Its rerun, at a load of 1.15 before and 5.00 after, passed. Seed 2 (load 3.10 before, 1.59 after) and seed 3 (1.59 before, 0.93 after) passed.
- **Each sabotage goes red on Postgres** (seed 1, VERDICT: FAIL as it should): `double-credit` fails checks 6a, 6b and 6c; `no-timer` fails 4, 5, 6a, 6b, 6c and 6e; `wipe-bucket`, an emptied table, fails 5, 6a, 6b, 6c, 6d and 6e. The last one also shows that the script reads the table.
- **The S3 run still passes** (seed 1, load 0.64 before, 1.17 after), and passed on `44bca65` too.

**Run by the orchestrator on `ce4382a`**, release build, on worker 02, next to H's runs:

| Store | Command | Result | 1-minute load before / after |
| --- | --- | --- | --- |
| Postgres, seed 1 | `python3 -I apps/bank-actor/run_e2e.py --store postgres --seed 1` | `VERDICT: PASS`, all 10 checks; 1,010 answered transfers and 100 answered deposits read back, none lost | 1.20 / 4.18 |
| S3 (LocalStack), seed 1 | the same without `--store` | `VERDICT: PASS`, all 10 checks; same counts | 4.47 / 2.29 |

A first Postgres bank run on `ce4382a` also passed but began at a load of 8.31, straight after the store tests, so it is not counted. The sabotage modes were not rerun on `ce4382a`.

What H did not run: the sabotage modes on S3 after its edit to `wipe-bucket`, more than one seed per sabotage, `run_machines.py`, the commit settings `on` and `off`, the `--postgres-url` and `TEMPERD_POSTGRES_URL` paths (every run used the script's own container), and the linter, clippy and fmt. H put no bug back into the Postgres path of `run_e2e.py` to watch a run go red: the sabotage runs are its controls. No timing is compared between S3 and Postgres runs.

### Reply times

**Source.** The numbers are from G's report, measured at commit `256cba7`. The orchestrator checked G's nine runs against G's raw files. This page's author read G's report, not the raw files. All numbers are milliseconds.

**What was run.** The "no timer" workload of `docs/timers.md`: one actor taking 32 messages at a time, 4,000 messages, with a second actor beside it sending one at a time. It ran as `timer_workload::measure_reply_times_no_timer`, in a release build, one run at a time under a lock so that no two timed runs overlap. Three runs on the in-process loopback S3 server, three on Postgres at `local` and three at `off`. The commands are in G's report. The `on` setting was not run: with one server and no replica it behaves as `local`.

**Where.** One machine of 16 cores shared with other agents' work (load average 1 to 6), Postgres 16 in a container on 127.0.0.1, no network between node and server. **These are not production numbers.** Production adds a network round trip to each store call, which was not measured.

Which runs count: a load average above 6 does not. Five first-pass runs were over it and were repeated ("redo"); only valid runs are below. The middle run of each three, the one with the middle p99, is marked ◆.

| Store | Run | Reply p50 | Reply p99 | Messages/s | Load before / after | Store calls p50 / p99 |
| --- | --- | --- | --- | --- | --- | --- |
| In-process | redo 1 | 7.9 | 17.7 | 3,791 | 4.06 / 4.85 | 0.42 / 0.67 |
| In-process | redo 2 ◆ | 8.2 | 19.4 | 3,591 | 1.09 / 1.09 | 0.43 / 0.71 |
| In-process | redo 3 | 8.7 | 20.0 | 3,490 | 1.09 / 1.25 | 0.44 / 0.62 |
| Postgres `local` | 1 | 9.1 | 19.0 | 3,376 | 5.93 / 5.12 | 1.34 / 2.44 |
| Postgres `local` | 2 ◆ | 9.3 | 17.4 | 3,361 | 5.12 / 5.90 | 1.24 / 2.50 |
| Postgres `local` | 3 | 9.2 | 17.3 | 3,339 | 5.90 / 5.11 | 1.41 / 2.43 |
| Postgres `off` | 1 | 7.9 | 17.8 | 3,767 | 5.11 / 5.79 | 0.49 / 0.82 |
| Postgres `off` | 2 ◆ | 7.6 | 18.8 | 3,831 | 5.79 / 5.46 | 0.47 / 0.71 |
| Postgres `off` | redo 3 | 7.8 | 19.3 | 3,820 | 1.25 / 1.87 | 0.48 / 0.72 |

The store-call column covers every call the node made during the load, from a timing wrapper around the store: about half reads and half creates, including background lease and bookkeeping calls, not only the two on the reply path. By kind, the create p50 was 1.54 to 1.61 at `local` with p99 2.47 to 2.58, and 0.57 to 0.63 at `off` with p99 0.73 to 0.86. Reads were 0.34 to 0.36 at all three.

**Against the 50 ms target.** Every reply p99, 17.3 to 20.0, is under 50 on that machine, on all three stores. That says the target was met there, not that it is met in production. The store's own share is small (store-call p99 0.6 to 2.5), so most of a reply is temperd's own work. `local` against `off` moves the p50 by about 1.5. The p99 ranges overlap (`local` 17.3 to 19.0, `off` 17.8 to 19.3), so nine runs do not separate the two settings on p99. Three runs each say little.

**The in-process run did not reproduce `docs/timers.md`.** That page's "no timer" row (3,552 messages a second, p50 8, p99 29, on November 8 on a machine with nothing else working on it) against the three valid in-process runs: p50 7.9 to 8.7 and the rate 3,490 to 3,791 agree with it. The p99, 17.7 to 20.0, is 9 to 11 lower. G did not find out why. The row's head differs from `256cba7`, and the load differed, and G did not run the row's head. So that p99 was not reproduced, and a lower p99 here should not be read as Postgres being better than S3.

**Followed up on November 10, 2026: the difference is not in the code and not in G's test.** The orchestrator ran the row's own test, `timer_workload::measure_entry_stall`, at the row's own commit, `ec92879`, and at `main` `4a37a95`, in release builds with cargo 1.99.1, one run at a time under the lock, on two machines (the raw files are not in this repository). The "no timer" row, no added latency:

| What ran | Machine | Messages/s | Reply p50 | Reply p99 |
| --- | --- | --- | --- | --- |
| The row in `docs/timers.md`, November 8, one run | not recorded | 3,552 | 8 | 29 |
| `ec92879`, the row's test, three runs | worker 02 | 4,098 to 4,141 | 7.0 to 7.2 | 15.6 to 17.0 |
| `ec92879`, the row's test, three runs | worker 03 | 3,481 to 3,749 | 7.9 to 8.3 | 18.7 to 22.8 |
| `4a37a95`, the row's test, two runs | worker 03 | 3,666 to 4,090 | 7.1 to 8.1 | 16.5 to 20.9 |
| `4a37a95`, G's test, two runs | worker 03 | 3,627 to 3,945 | 7.5 to 8.1 | 18.0 to 20.6 |

The row's commit gives 15.6 to 22.8 today, the same range as `main`, so nothing merged since November 8 changed this number, and G's test gives the same range as the row's test. The rows of that table with 20 ms and 50 ms of added latency came out within a few percent of the page on rate and p50. Only the four rows with no added latency, which the machine's processors limit, were worse on November 8. This p99 follows the machine's load closely: a third run at `4a37a95` that overlapped a build on the same machine (load about 10) gave 1,159 messages a second and a p99 of 80.8, and is not counted above. Even on quiet machines the p99 moved by 4 to 5 between runs and differed by about 4 between the two machines. What the November 8 machine was doing is not known: that run's raw output was not found. So compare Postgres only with a baseline taken on the same machine on the same day, as the table above this one does, and do not use the 29 as the S3 number.

**Left out:** the `on` setting, a real network, a replica, a failover, the connection pool, production disks, more than one node, the other rows of `docs/timers.md`, and temperd's real write rate (one busy actor is about 3,300 to 3,900 messages a second here, far below the rate at which `local` fell behind in the planning page's store-only tests; inferred, not measured here). The measurement is an `#[ignore]`d test, so no gate run executes it.

## What the tests leave out

- **Large deletes.** A delete of a 240 MiB object outlasted the store's 2 s limit and succeeded on the next try. No test checks that the store gives a large delete enough time, and deleting old epochs, which would do it, is not built. The owner accepted this on November 10, 2026: objects of that size are not expected in the workloads the owner has in mind.
- **A real cluster.** Every test uses one Postgres server in a container on the same machine. Nothing ran on the upstream team's Postgres platform.
- **A replica.** There is none in any test. So `on` behaves as `local`, and the warning that a wait for the replica was cancelled cannot be produced. The mapping of that warning to "failed" is a unit test only.
- **A failover.** No test promotes a replica. What a failover loses at each commit setting comes from Postgres's documentation and the planning page's tests, not from this repository.
- **The connection pool.** the upstream team's proxy that shares database connections among clients was never in the path.
- **Production disks and a real network.** Times are from one machine with no network between client and server. How `local` behaves at temperd's real write rate is unknown, because that rate is.
- **Durability.** "Nothing answered is lost" is assumed, not checked, and so is "one primary at a time".
- **Real S3.** As before, nothing here ran on real S3. LocalStack imitates S3.
- **Listing at scale.** Whether the list statement uses the index efficiently at a million keys was not checked.
- **The commit settings `on` and `off`** in the store tests, the bank and the contract tests: only `local` ran. The reply times ran `local` and `off`.
- **Load.** F's store-test runs were taken at a load average of 4.6 to 7.3, above the 6 the repository asks for, and the orchestrator's at 0.78 to 8.31 (the tests raise the load themselves), so they say nothing about time.
- **The gate.** Nothing on this page comes from a gate run.
- **The simulator against Postgres.** The simulator does not run the SQL. Only the contract scripts connect the two.

## How the code differs from the plan

- **The trait is not `async fn`.** It is `fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a>`, where `Answer` is a boxed future, in `temperd_ownership::store`. `docs/ownership.md` says so.
- **The checksum is optional.** The two write statements take a NULL checksum and then skip the check.
- **The table is created at every startup**, under an advisory lock, and left alone if it exists.
- **A Postgres flag with `--store s3` is refused**, not ignored.
- **Connections are not encrypted.** The crate has no TLS library.
- **`CONNECTIONS` is 8** and the largest file for a read defaults to 256 MiB; both are constants to tune.

- **A read of a key past 1,024 bytes answers `Failed` on Postgres,** where LocalStack answers `Missing`. The store refuses the key before sending anything. One test's check changed to hold on both (see "Store tests on Postgres").
- **A conditional write with a bad checksum answers `Failed` on Postgres,** where S3 answers `Conflict`, because S3 decides the condition first. The simulated store answers `Failed` too. One test skips that check on Postgres and asserts `Failed`.
- **Tags are bare hex on Postgres,** where S3's are quoted. Two tests skip the check that a tag is quoted.
- **Six tests about S3's 409 answer have no Postgres counterpart,** because Postgres makes the second writer wait. Two more of the 66 do not carry over (see the list).
- **The test wrapper `Recorder` stands in front of every test node's store, on both stores,** in place of the HTTP proxy. It acts on operations and not HTTP requests, and can carry out a write and give the node `Failed` instead of the store's answer. The proxy remains as `HttpRecorder` for the two tests that check the S3 adapter itself.
- **`wipe-bucket` on Postgres empties the whole table,** leases included. On S3 it keeps the leases.
- **The bank's script starts its own container** when given no URL, and not B's runner, which runs test files.

### Serving nodes

`Node::start_configured` accepts a `StoreChoice` separately from
`NodeSettings`. The original constructors still use S3. Both choices
share the request semaphore and the existing file and database budgets.

For `temper-serve`, use `--store postgres --postgres-url-file <path>`
instead of the S3 endpoint and keys. Keep `--bucket` as the vault namespace.
The URL file contains one connection string. Use a dedicated database per
cluster. This option selects an object store and does not migrate data.
The default commit setting is local. Peer TLS remains required unless
`--peer-plaintext` is specified without any node TLS files.
`--incremental-vacuum` is independent of both choices.

Run `scripts/postgres_tests.py --test node_listing --filter postgres` for
the timed write and clean-disk restart test. Without the configured test
database that case reports a skip.
