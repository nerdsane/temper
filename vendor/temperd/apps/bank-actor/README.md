# A small bank on `#[actor]`

The same bank as `apps/bank`, written on temperd's typed layer: `#[actor]`, protobuf messages, `Handler<M>`, `ctx.request`, `Response`, `ctx.set_timer` and `System`. It's a working demonstration, outside the gate, with its own empty `[workspace]`. `apps/bank` stays as it is, for comparison.

## Run it

```sh
python3 apps/bank-actor/run_e2e.py
```

This needs cargo, Docker and `registry.ddbuild.io/images/mirror/localstack/localstack:4.2.0`, with port 45681 free (`--port` changes it). It builds the app, starts LocalStack, drives the steps, prints one verdict per step and removes the container, the nodes and their disks. A run takes about 90 s after the first build. Logs stay in `target/e2e-runs/` under the build directory, or in `--out`.

The last line is the result: `VERDICT: PASS` or `VERDICT: FAIL`. The exit code agrees with it.

| Switch | What it breaks | What should go red |
| --- | --- | --- |
| `--sabotage double-credit` | `Credit` loses its repeat check. | Total money, each balance, each transfer once. |
| `--sabotage no-timer` | A check timer does nothing. | Timers, and the money a held credit never delivers. |
| `--sabotage wipe-bucket` | The script deletes everything in the bucket but the leases, before the restart. | The restart and everything after it. |

On Postgres, `wipe-bucket` empties the whole `objects` table, leases included, where on S3 it keeps the leases.

### On Postgres

```sh
python3 apps/bank-actor/run_e2e.py --store postgres [--postgres-url URL] [--postgres-commit local|on|off] [--seed N]
```

The nodes run with `--store postgres`, and every check is the same. The URL is `--postgres-url`, else `TEMPERD_POSTGRES_URL`, else the script starts a `pg-h-e2e-bank-actor-PID` container of Postgres 16 on 127.0.0.1 and removes it. It reads the `objects` table with `psql`, which must be on the PATH. `run_machines.py` runs on S3 only.

`--call-timeout-ms N` sets how long a call waits (500 by default). `0` leaves a call to the node's budget of 20 s, which blocks a client worker the way `apps/bank`'s do.

## Run it across machines

```sh
python3 apps/bank-actor/run_machines.py --name NAME [--seed N] [--victim 1|2|3] [--restart-after-s S] [--sabotage ...]
python3 apps/bank-actor/run_machines.py --name NAME --transfers 4000 --kill-at 0.7 --fault stall:2-3:12   # or cut:2>1:8, stall:s3@2:12
python3 apps/bank-actor/run_machines.py --name NAME --one-machine     # the same driver, with no tunnels, for comparison
python3 apps/bank-actor/run_machines.py --name NAME --measure         # round trips and clocks, with no nodes
python3 apps/bank-actor/run_machines.py --cleanup                     # stops what a crashed run left, and shows that nothing remains
```

It runs node 1 and LocalStack on this machine, node 2 on `workspace-arun-worker-02` and node 3 on `workspace-arun-worker-03`. Those names are in the script, and it touches no other machine. It needs the key `~/.ssh/id_ed25519_workspace_peers`, Docker and the same image here. Everything on the other machines goes under `~/temperd-real-machines/`, and logs stay there.

`run_e2e.run` drives the load and prints the verdicts, so they are that script's. The script's docstring draws the forwards. Three things differ from `run_e2e.py`:

- **The killed node comes back,** with the same number, its next boot and the same disk, by default 3 s after the kill. In this script's logs it is `node-10N`, so that "ran elsewhere" means "in another process". `--restart-after-s -1` leaves it dead, which is the only way to see the other nodes take over its accounts while load runs: a fast restart gets them all back first.
- **Each ssh uses its own config file.** `~/.ssh/config` multiplexes sessions to a workspace, which hands a forward to the master and exits 0, and forwards the workspaces daemon's socket, which takes it from whoever held it.
- **A tunnel's proxy has to die with it.** `workspaces resume-if-paused` outlives a killed ssh and holds the socket, and then nothing downstream hears of the cut.

## The application

Each account is an actor, `account/42`, holding one saved value, `AccountState`, and a copy of it in memory.

| Message | Reply | What it does |
| --- | --- | --- |
| `Deposit { id, amount }` | `Deposited` | Adds to the balance. A repeated ID does nothing. |
| `Balance` | `Amount` | The balance. |
| `Transfer { id, to, amount, check_ms, hold }` | `Transferred` | Takes the money and, in the same commit, sets a check timer and makes a `Credit` request. A repeated ID does nothing. More than the balance is declined. `hold` keeps the first request back, so only the timer can finish the transfer. |
| `Credit { transfer_id, from, amount }` | `Credited` | Adds the money. A repeated ID adds nothing. |
| `Response<Credit>` | | Marks the transfer settled. |
| `Timer<Check>` | | Counts the firing. If the transfer is still pending, makes the request again and sets the timer again. |
| `Dump` | `AccountState` | Everything, for the checks. |

**Why a transfer still needs a timer.** A request leaves with the commit, and everything after that is memory. A crash of the sender's node forgets it and no `Response` ever comes. So the timer is what makes a transfer finish, the repeat check on `Credit` is what makes that safe, and the pending state is what the timer reads.

**The timer always fires.** `crates/temperd/tests/transfer.rs` cancels its timer in the `Response`. This bank doesn't, for the same reason `apps/bank` doesn't: every transfer's timer firing is one of the run's checks.

## The request handler

`System`'s calls run inside a node, so each node has a client port on loopback, with no TLS or authentication: `CALL <tag> <timeout_ms> <actor> <message>` answers `END <tag> OK|HANDLER|NEVERRAN|UNKNOWN|TIMEDOUT|BADREPLY|NOTREGISTERED <text>`. It turns a line of text into one typed call and the typed reply into the text `apps/bank` answers with, so that the script's checks read the same words. It's not the thing under test.

```sh
bank-actor certs --dir tls --nodes 1
AWS_ACCESS_KEY_ID=test AWS_SECRET_ACCESS_KEY=test AWS_REGION=us-east-1 \
  bank-actor node --node 1 --root /some/empty/dir --bucket bank --s3-endpoint http://127.0.0.1:45681 --tls-dir tls
# It prints READY ... client_port=<port> once it holds its lease, and exits with status 3 if its node stops
bank-actor call --port <port> --actor account/42 deposit 1 100
```

`--idle-ms`, `--scan-ms`, `--scanner-renew-ms`, `--scanner-expiry-ms`, `--rewake-ms` and `--rewake-cap-ms` change the settings with those names, through `Builder::idle_after` and `Builder::timer_scan`. Without them a node uses production's values.

`--port` and `--client-port` fix the node's messaging port and its client port, both on loopback. Without them each takes whichever port is free. A node publishes its messaging address in its lease, so `--port` is what lets other machines reach it at a known `127.0.0.1:<port>` through a forward.

## What a run does, and how it differs from `apps/bank`'s

The steps, numbers and checks are `apps/bank/README.md`'s, and `run_e2e.py` started as a copy of that script. The differences:

- **A worker that hears no answer moves on.** A call has a timeout, the work goes back on a queue, and new work comes first. Taking the same stuck work again would put all 16 workers back on the dead node's accounts.
- **Probes and `lease_gap.txt`.** During the load, reads of healthy accounts, and of a few on the node that dies, go through the surviving nodes. Each call is recorded, and `lease_gap.txt` beside the logs says, second by second, what the nodes and the client did around the kill.
- **"Messaged first" looks for a `Response`,** which is what took the place of the `Ack`.
- **Two printed lines have no match, and neither is a check.** A node that stops by itself prints why and exits with status 3, which this run doesn't look for, and `System` doesn't report how a handler's sends ended, so the run prints `Response`s that said a request failed, and `request_counts`.

## What this shows, and what it doesn't

The same list as `apps/bank/README.md`: no real S3, no real machines or network, no rolling deploy, a small size, shortened timer scans, an unprotected client port, and three kills at times the script doesn't choose precisely. A green run says these runs passed, and nothing about every schedule.
