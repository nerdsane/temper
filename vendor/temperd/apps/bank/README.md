# A small bank on temperd

A real application on the low-level `Actor` trait: separate node processes, the real `Bucket` adapter against LocalStack's S3 API, and gRPC with mutual TLS between nodes. It's a working demonstration, outside the gate. It has its own empty `[workspace]`, so nothing about the root workspace, `check.sh`, `check_fast.py` or `run_tests.py` changes.

## Run it

```sh
python3 apps/bank/run_e2e.py
```

This needs cargo, Docker and `registry.ddbuild.io/images/mirror/localstack/localstack:4.2.0`, with port 45671 free (`--port` changes it). It builds the app, starts LocalStack, drives the steps, prints one verdict per step and removes the container, the nodes and their disks. A run takes about 2 minutes after the first build, and a sabotaged one up to about 6, because it waits out the limits on what never happens. Logs stay in `apps/bank/target/e2e-runs/`, and each node's log has an `EV` line for what its actors did and a `COUNTS` line every 2 s.

The last line is the result: `VERDICT: PASS` or `VERDICT: FAIL`. The exit code agrees with it.

To see the verdicts go red:

| Switch | What it breaks | What should go red |
| --- | --- | --- |
| `--sabotage double-credit` | `Credit` loses its repeat check. | Total money, each balance, each transfer once. |
| `--sabotage no-timer` | A check timer does nothing. | Timers, and the money a held credit never delivers. |
| `--sabotage wipe-bucket` | The script deletes everything in the bucket but the leases, before the restart. | The restart and everything after it. This is the control for "from the bucket alone". |

## The application

Each account is an actor, such as `account/42`, and all its state is rows in its own database. A message is one line of text.

| Message | What it does |
| --- | --- |
| `deposit <id> <amount>` | Adds to the balance and answers with it. A repeated ID does nothing. |
| `balance` | Answers with the balance. |
| `transfer <id> <to> <amount> <check_ms> <send\|hold>` | Takes the money and, in the same commit, sets a check timer and sends a `credit` through `ctx.send`. A repeated ID does nothing. More than the balance is declined. `hold` keeps the first `credit` back, so only the timer can finish the transfer. |
| `credit <id> <from> <amount>` | Adds the money and sends an `ack` back. A repeated ID adds nothing. |
| `ack <id>` | Marks the transfer settled. |
| `dump` | Every row, on one line, for the checks. |

**Why there's an `ack`.** `ctx.send` leaves with the commit, but it isn't durable after it. A send lost with its node, or a send with a broken connection, tells nobody but a log line on the sending node. So the timer is what makes a transfer finish: when it fires and finds no `ack`, it sends the `credit` again and sets itself again. The repeat check on `credit` is what makes that safe. The run shows this happening.

## Using a node by hand

```sh
bank certs --dir tls --nodes 1
AWS_ACCESS_KEY_ID=test AWS_SECRET_ACCESS_KEY=test AWS_REGION=us-east-1 \
  bank node --node 1 --root /some/empty/dir --bucket bank --s3-endpoint http://127.0.0.1:45671 --tls-dir tls
# It prints READY ... client_port=<port>
bank call --port <port> --actor account/42 deposit 1 100
```

temperd has no way for a program that isn't a node to reach an actor, so each node has a client port on loopback, with no TLS or authentication: `CALL <tag> <budget_ms> <actor> <message>` answers `END <tag> OK|HANDLER|NEVERRAN|UNKNOWN <text>`. It's fit for a demonstration and nothing else.

`--idle-ms`, `--scan-ms`, `--scanner-renew-ms`, `--scanner-expiry-ms`, `--rewake-ms` and `--rewake-cap-ms` change the settings with those names. Without them a node uses production's values. `run_e2e.py` shortens the scan and its backoff, so a run doesn't wait minutes for a scan of 60 s. Everything else, the 10 s lease and the 300 s idle time among them, is production's.

## What a run does

1. **Start.** Three nodes, each with its own empty directory, and one bucket. 100 accounts open with known deposits, each through its home node, so that each node holds about a third.
2. **Transfers.** 1,000 at 100 a second, through random nodes, with repeats of both `transfer` and `credit`, some declined and some held.
3. **Kill.** SIGKILL of node 2 part-way through, with transfers still running. The client re-sends the same ID after anything short of an answer, and counts each kind of failure.
4. **Timers.** Five accounts homed on the killed node set a timer and then get no message, two of them due while the node is dead and before its lease ends. They have to fire elsewhere, and the run fails if one handled a message first.
5. **Restart.** Five more accounts set timers. Every node is killed and its directory deleted, no node runs until those timers are past due, and three new nodes with new names start on empty directories. Nothing messages those accounts until the timers have fired, and then every account is read back.
6. **Check.** Each account's rows against what this script was told, which it keeps in its own ledger: total money, each balance, each transfer once on both sides, every answered write, every timer.

## What this shows, and what it doesn't

It shows a real application working through real processes, real gRPC with mutual TLS on loopback and the real S3 adapter, with one node killed under load and then a whole cluster replaced.

It doesn't show:

- **Real S3.** LocalStack imitates S3, and it doesn't check signatures. Latency here says nothing about real storage.
- **Real machines or a network.** Every process is on one machine, on loopback, sharing one clock.
- **A rolling deploy or a mix of versions.** Every node runs one build, and the message format has no versioning.
- **Size.** 100 small accounts, about 1,000 transfers and about 2 minutes. No large actors and no soak.
- **Production's timing.** The scan and its backoff are shortened, so firing delays are not production's.
- **A secure client.** The client port has no TLS or authentication.
- **Every crash point.** A run has three kills at times it doesn't choose precisely, so it reaches only some of the windows. A green run says these runs passed, and nothing about every schedule.
