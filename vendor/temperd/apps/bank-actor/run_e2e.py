#!/usr/bin/env python3
"""Run the `#[actor]` bank end to end: three node processes against one LocalStack bucket, or against one Postgres.

    python3 apps/bank-actor/run_e2e.py [--sabotage double-credit|no-timer|wipe-bucket] [--transfers N] [--port N]
        [--call-timeout-ms N] [--store s3|postgres] [--postgres-url URL] [--postgres-commit local|on|off]

`--store s3` is the default, and a run on it is the run this script always made. `--store postgres` runs the same nodes with
`--store postgres` and the same checks against a Postgres 16 whose `objects` table plays the bucket's part. The URL is
`--postgres-url`, else `TEMPERD_POSTGRES_URL`, else this script starts a container of its own on 127.0.0.1 and removes it.
It reads and empties the table with `psql`, which must be on the PATH. `wipe-bucket` on Postgres empties the whole `objects`
table, leases included, where on S3 it keeps the leases.

This is `apps/bank/run_e2e.py`'s scenario, numbers and checks. It differs in three ways, and README.md says why: a call has a
timeout and a worker that hears none moves on to other work, probes read accounts during the lease gap, and what `System` does
not show (a node stopping, wake counts, how a handler's sends ended) is not printed.

This starts LocalStack, starts the nodes, drives the steps below, prints a verdict for each and removes
what it started. It keeps its logs, and prints where. It exits 0 only if every verdict passed, and a
sabotaged run is meant to fail. See README.md.

    1. Start three nodes, and open accounts with known deposits, each through its home node.
    2. Send transfers, including ones between actors on different nodes.
    3. While they run, SIGKILL one node, and keep going.
    4. Fire timers, including ones whose holder was the killed node, on actors nothing messages.
    5. SIGKILL the rest, delete their disks, start new nodes on empty disks, read back from the bucket.
    6. Check the bucket's rows against what this script was told.

Each client call and each probe is recorded, and `lease_gap.txt` beside the logs says, second by second around the kill, what
the surviving nodes did and whether healthy accounts were served.

LocalStack imitates S3, and every process is on this machine.
"""

import argparse
import collections
import ctypes
import json
import os
from pathlib import Path
import random
import re
import resource
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
IMAGE = "registry.ddbuild.io/images/mirror/localstack/localstack:4.2.0"
BUCKET = "bank"
POSTGRES_IMAGE = "registry.ddbuild.io/images/mirror/postgres:16"
FIRST_NODES = [1, 2, 3]
VICTIM = 2
NEW_NODES = [11, 12, 13]
START_BALANCE = 1_000
QUIET = 5
# A normal transfer's check timer, and the ones that must outlast a kill. The lease is 10 s.
CHECK_MS = 25_000
QUIET_KILL_CHECK_MS = 30_000
# Due while its holder is dead and its lease has not ended.
DUE_WHILE_DEAD_CHECK_MS = 3_000
# Due while no node at all is running.
DUE_WHILE_DOWN_CHECK_MS = 20_000
# How far through the load the timers on the node about to die are set, and the kill comes.
QUIET_TIMERS_AT = 0.25
KILL_AT = 0.4
# How long a worker waits for one call before it moves on to other work. The lease is 10 s. 0 means no timeout, which leaves
# a call to the node's budget of 20 s, and a worker blocked on it, as in `apps/bank`.
CALL_TIMEOUT_MS = 500
# The longest a node holds a call with no timeout: its budget, and the same again to be sure.
LONGEST_CALL_S = 40
PROBE_BEFORE_KILL_S = 5
PROBE_AFTER_KILL_S = 20
RATE_PER_SECOND = 100
# Production's scan is once a minute, which would make this a much longer run. Everything else is
# production's value, the idle time and the lease among them.
FAST_SCAN = ["--scan-ms", "2000", "--scanner-renew-ms", "1000", "--scanner-expiry-ms", "5000",
             "--rewake-ms", "3000", "--rewake-cap-ms", "5000"]


def say(text):
    print(text, flush=True)


# ---- What this run started, all of which it removes ----


class Started:
    def __init__(self, port, out, store="s3", postgres_url=None, postgres_commit="local"):
        self.port = port
        self.out = out
        self.store = store
        self.postgres_url = postgres_url
        self.postgres_commit = postgres_commit
        self.container = (f"temperd-e2e-bank-actor-{os.getpid()}" if store == "s3"
                          else f"pg-h-e2e-bank-actor-{os.getpid()}")
        self.has_container = False
        self.scratch = Path(tempfile.mkdtemp(prefix="bank-actor-", dir=out))
        self.procs = {}
        self.ports = {}
        self.endpoint = f"http://127.0.0.1:{port}"

    def container_up(self):
        if self.store == "postgres":
            return self.postgres_up()
        subprocess.run(["docker", "run", "-d", "--name", self.container, "--label", "temperd-e2e-bank-actor=1",
                        "-p", f"127.0.0.1:{self.port}:4566", "-e", "SERVICES=s3", "-e", "EAGER_SERVICE_LOADING=1",
                        IMAGE], check=True, stdout=subprocess.DEVNULL)
        self.has_container = True
        deadline = time.time() + 120
        while time.time() < deadline:
            try:
                with urllib.request.urlopen(f"{self.endpoint}/_localstack/health", timeout=2) as r:
                    if json.load(r)["services"].get("s3") in ("available", "running"):
                        break
            except OSError:
                pass
            time.sleep(1)
        else:
            sys.exit("LocalStack did not come up")
        urllib.request.urlopen(urllib.request.Request(f"{self.endpoint}/{BUCKET}", method="PUT"), timeout=10)

    def postgres_up(self):
        """The Postgres to use: the one named by a URL, else a container of this script's own."""
        if self.postgres_url is None:
            subprocess.run(["docker", "run", "-d", "--name", self.container, "--label", "pg-h-e2e-bank-actor=1",
                            "-p", "127.0.0.1::5432", "-e", "POSTGRES_PASSWORD=temperd", POSTGRES_IMAGE],
                           check=True, stdout=subprocess.DEVNULL)
            self.has_container = True
            mapped = subprocess.run(["docker", "port", self.container, "5432/tcp"], check=True, capture_output=True,
                                    text=True).stdout.split()[0]
            self.postgres_url = f"postgres://postgres:temperd@127.0.0.1:{mapped.rsplit(':', 1)[1]}/postgres"
        deadline = time.time() + 120
        while time.time() < deadline:
            if subprocess.run(["psql", self.postgres_url, "-Atc", "SELECT 1"], capture_output=True).returncode == 0:
                return
            time.sleep(1)
        sys.exit("Postgres did not come up")

    def psql(self, sql, **variables):
        """One statement's output, one row to a line. Values travel as psql variables, so a key is never spliced in."""
        args = ["psql", self.postgres_url, "-v", "ON_ERROR_STOP=1", "-At", "-f", "-"]
        for name, value in variables.items():
            args += ["-v", f"{name}={value}"]
        done = subprocess.run(args, input=sql, capture_output=True, text=True, timeout=60)
        if done.returncode:
            raise OSError(f"psql failed: {done.stderr.strip()}")
        return done.stdout

    def store_args(self):
        """The flags that point a node at the store. S3's are what they have always been."""
        if self.store == "postgres":
            return ["--store", "postgres", "--postgres-url", self.postgres_url,
                    "--postgres-commit", self.postgres_commit]
        return ["--bucket", BUCKET, "--s3-endpoint", self.endpoint]

    def start_node(self, exe, node, sabotage):
        root = self.scratch / f"root-{node}"
        root.mkdir()
        if any(root.iterdir()):
            sys.exit(f"{root} is not empty")
        env = {k: v for k, v in os.environ.items() if not k.startswith("AWS_")}
        env.update(AWS_ACCESS_KEY_ID="test", AWS_SECRET_ACCESS_KEY="test", AWS_REGION="us-east-1",
                   AWS_EC2_METADATA_DISABLED="true", AWS_CONFIG_FILE="/dev/null",
                   AWS_SHARED_CREDENTIALS_FILE="/dev/null")
        log = self.out / f"node-{node}.log"
        with open(log, "w") as stream:
            self.procs[node] = subprocess.Popen(
                [exe, "node", "--node", str(node), "--root", str(root), *self.store_args(),
                 "--tls-dir", str(self.scratch / "tls"), "--sabotage", sabotage, *FAST_SCAN],
                env=env, stdout=stream, stderr=subprocess.STDOUT, preexec_fn=child_limits)
        deadline = time.time() + 60
        while time.time() < deadline:
            found = re.search(r"READY .*client_port=(\d+)", log.read_text())
            if found:
                self.ports[node] = int(found.group(1))
                return
            if self.procs[node].poll() is not None:
                sys.exit(f"node {node} exited at start:\n{log.read_text()}")
            time.sleep(0.05)
        sys.exit(f"node {node} did not start")

    def wait_for_lease(self, node):
        deadline = time.time() + 60
        while time.time() < deadline:
            try:
                if self.store == "postgres":
                    if self.psql("SELECT 1 FROM objects WHERE key = :'k'", k=f"nodes/{node}.json").strip():
                        return
                    time.sleep(0.2)
                    continue
                urllib.request.urlopen(f"{self.endpoint}/{BUCKET}/nodes/{node}.json", timeout=5).read()
                return
            except (urllib.error.URLError, OSError, subprocess.TimeoutExpired):
                time.sleep(0.2)
        sys.exit(f"node {node} took no lease")

    def kill(self, node):
        proc = self.procs.pop(node)
        self.ports.pop(node, None)
        proc.send_signal(signal.SIGKILL)
        return proc.wait()

    def delete_disk(self, node):
        shutil.rmtree(self.scratch / f"root-{node}")

    def get_object(self, key):
        if self.store == "postgres":
            return self.psql("SELECT convert_from(bytes, 'UTF8') FROM objects WHERE key = :'k'", k=key).rstrip("\n").encode()
        with urllib.request.urlopen(f"{self.endpoint}/{BUCKET}/{key}", timeout=5) as r:
            return r.read()

    def delete_object(self, key):
        if self.store == "postgres":
            self.psql("DELETE FROM objects WHERE key = :'k'", k=key)
            return
        quoted = urllib.request.quote(key)
        urllib.request.urlopen(urllib.request.Request(f"{self.endpoint}/{BUCKET}/{quoted}", method="DELETE"), timeout=10)

    def objects(self):
        """Every key in the bucket, or in the `objects` table."""
        if self.store == "postgres":
            return [k for k in self.psql("SELECT key FROM objects ORDER BY key").split("\n") if k]
        keys, token = [], None
        while True:
            url = f"{self.endpoint}/{BUCKET}?list-type=2"
            if token:
                url += "&continuation-token=" + urllib.request.quote(token)
            with urllib.request.urlopen(url, timeout=30) as r:
                root = ET.fromstring(r.read())
            ns = {"s3": root.tag.split("}")[0].strip("{")}
            keys += [c.findtext("s3:Key", namespaces=ns) for c in root.findall("s3:Contents", ns)]
            token = root.findtext("s3:NextContinuationToken", namespaces=ns)
            if not token:
                return keys

    def remove(self):
        for node in list(self.procs):
            self.kill(node)
        if self.has_container:
            subprocess.run(["docker", "rm", "-f", self.container], stdout=subprocess.DEVNULL)
            self.has_container = False
        shutil.rmtree(self.scratch, ignore_errors=True)


def child_limits():
    """A process started over plain ssh has a soft limit of 1,024 files, and a node dies with this script."""
    _, hard = resource.getrlimit(resource.RLIMIT_NOFILE)
    want = 65_536 if hard == resource.RLIM_INFINITY else min(65_536, hard)
    resource.setrlimit(resource.RLIMIT_NOFILE, (want, hard))
    ctypes.CDLL("libc.so.6").prctl(1, signal.SIGKILL)  # PR_SET_PDEATHSIG


# ---- The client ----


# How each way a call can fail is counted, apart from `NEVERRAN`, which says why.
FAILURES = {"LOST": "connection lost, may have run", "UNKNOWN": "unknown, may have run", "HANDLER": "handler error",
            "TIMEDOUT": "timed out, may have run", "BADREPLY": "bad reply", "NOTREGISTERED": "not registered"}


class Client:
    """One connection per thread and node. `ask` keeps trying until an answer comes, which is safe only
    because every write here carries an ID its account checks. Each failure is counted by what it says."""

    def __init__(self, started, timeout_ms):
        self.started = started
        self.timeout_ms = timeout_ms
        self.local = threading.local()
        self.lock = threading.Lock()
        self.counts = {}
        self.tag = 0
        # (began, ended, account, node it went through, how it ended, who asked)
        self.calls = []

    def count(self, what):
        with self.lock:
            self.counts[what] = self.counts.get(what, 0) + 1

    def connection(self, port):
        connections = self.local.__dict__.setdefault("connections", {})
        if port not in connections:
            sock = socket.create_connection(("127.0.0.1", port), timeout=5)
            sock.settimeout(LONGEST_CALL_S)
            connections[port] = (sock, sock.makefile("r"))
        return connections[port]

    def forget(self, port):
        connections = self.local.__dict__.setdefault("connections", {})
        held = connections.pop(port, None)
        if held:
            held[0].close()

    def once(self, port, actor, message):
        with self.lock:
            self.tag += 1
            tag = self.tag
        sock, reader = self.connection(port)
        sock.sendall(f"CALL {tag} {self.timeout_ms} {actor} {message}\n".encode())
        line = reader.readline()
        if not line:
            raise ConnectionError("the node closed the connection")
        # A node writes an answer in pieces, so one killed part way through leaves a line with no end.
        if not line.endswith("\n"):
            raise ConnectionError(f"the node closed the connection during an answer: {line!r}")
        word, got, kind, *rest = (*line.rstrip("\n").split(" ", 3), "", "")[:4]
        if word != "END" or got != str(tag) or (kind != "NEVERRAN" and kind not in FAILURES and kind != "OK"):
            raise ConnectionError(f"a bad answer: {line!r}")
        return kind, rest[0]

    def attempt(self, actor, message, via=None, who="worker"):
        """One try. Its answer, or None with why in `self.local.last`."""
        live = dict(self.started.ports)
        node = via if via in live else random.choice(list(live))
        port = live[node]
        began = time.time()
        try:
            kind, text = self.once(port, actor, message)
        except OSError as error:
            kind, text = "LOST", str(error)
            self.forget(port)
        with self.lock:
            self.calls.append((began, time.time(), int(actor.split("/")[1]), node, kind, who))
        if kind == "OK":
            self.count("answered")
            return text
        self.count(f"never ran: {text}" if kind == "NEVERRAN" else FAILURES[kind])
        self.local.last = f"{kind} {text}"
        return None

    def ask(self, actor, message, via=None, limit_s=180):
        deadline = time.time() + limit_s
        while time.time() < deadline:
            text = self.attempt(actor, message, via, who="script")
            if text is not None:
                return text
            time.sleep(0.2)
        raise TimeoutError(f"{actor} {message}: no answer in {limit_s} s, last {self.local.last}")


# ---- What the logs and the rows say ----


def events(out):
    """Every `EV` line of every node's log, in the order each node wrote them."""
    found = []
    for path in sorted(out.glob("node-*.log")):
        node = int(path.stem.split("-")[1])
        for line in path.read_text().splitlines():
            if line.startswith("EV "):
                words = line.split(" ")
                fields = dict(word.split("=", 1) for word in words[2:] if "=" in word)
                found.append((node, words[1], fields))
    return found


def fired_events(out):
    return [fields for _, kind, fields in events(out) if kind == "fired"]


def last_counts(out):
    """The last `COUNTS` line of each node."""
    counts = {}
    for path in sorted(out.glob("node-*.log")):
        for line in path.read_text().splitlines():
            if line.startswith("COUNTS "):
                fields = dict(word.split("=") for word in line.split(" ")[1:])
                counts[fields["node"]] = fields
    return counts


def parse_dump(text):
    rows = {"dep": {}, "out": {}, "in": {}, "fired": {}}
    balance = None
    for word in text.split(" "):
        key, value = word.split("=", 1)
        if key == "balance":
            balance = int(value)
            continue
        table, id_ = key.split("/", 1)
        rows[table][int(id_)] = value.split(":")
    return balance, rows


def read_all(client, accounts, threads=8):
    """Every account's rows, through whichever nodes are up."""
    dumps = {}
    lock = threading.Lock()
    todo = list(accounts)

    def work():
        while True:
            with lock:
                if not todo:
                    return
                account = todo.pop()
            parsed = parse_dump(client.ask(actor_of(account), "dump"))
            with lock:
                dumps[account] = parsed

    run_all([work] * threads)
    return dumps


def run_all(jobs):
    threads = [threading.Thread(target=job) for job in jobs]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()


def actor_of(account):
    return f"account/{account}"


# ---- The verdicts ----


class Verdicts:
    def __init__(self):
        self.lines = []
        self.began = time.time()

    def add(self, name, ok, text, began):
        mark = "PASS" if ok else "FAIL"
        self.lines.append((name, ok))
        say(f"[{mark}] {name}: {text} ({time.time() - began:.1f} s)")

    def all_passed(self):
        return all(ok for _, ok in self.lines)


def wait_until(limit_s, done):
    deadline = time.time() + limit_s
    while time.time() < deadline:
        if done():
            return True
        time.sleep(0.5)
    return done()


# ---- The run ----


class Ledger:
    """What this script was told. The checks compare the bucket's rows with this, and not with themselves."""

    def __init__(self):
        self.lock = threading.Lock()
        self.deposits = {}
        self.answered_deposits = set()
        self.transfers = {}
        self.answered = {}
        self.repeats_sent = 0
        self.repeats_said_repeat = 0
        self.credit_repeats = 0

    def state_of(self, id_):
        reply = self.answered[id_]
        if reply.startswith("declined") or reply.startswith("repeat declined"):
            return "declined"
        return "applied"


def transfer_message(id_, target, amount, check_ms, hold):
    return f"transfer {id_} {actor_of(target)} {amount} {check_ms} {'hold' if hold else 'send'}"


def transfer(client, ledger, id_, source, target, amount, check_ms, hold, via=None):
    message = transfer_message(id_, target, amount, check_ms, hold)
    with ledger.lock:
        ledger.transfers[id_] = (source, target, amount, hold)
    reply = client.ask(actor_of(source), message, via=via)
    with ledger.lock:
        ledger.answered[id_] = reply
    return message


def run(args, started, exe, out):
    verdicts = Verdicts()
    rng = random.Random(args.seed)
    accounts = list(range(args.accounts))
    homes = {a: FIRST_NODES[a % 3] for a in accounts}
    client = Client(started, args.call_timeout_ms)
    ledger = Ledger()

    # ---- 1. Start ----
    began = time.time()
    for node in FIRST_NODES:
        started.start_node(exe, node, node_sabotage(args))
    for node in FIRST_NODES:
        started.wait_for_lease(node)

    def open_accounts(part):
        def work():
            for a in part:
                amount = START_BALANCE + a
                reply = client.ask(actor_of(a), f"deposit {a} {amount}", via=homes[a])
                with ledger.lock:
                    ledger.deposits[a] = amount
                    if reply == f"ok {amount}" or reply.startswith("repeat"):
                        ledger.answered_deposits.add(a)
        return work

    run_all([open_accounts(accounts[i::8]) for i in range(8)])
    holders = {}
    for node, kind, fields in events(out):
        if kind == "deposit":
            holders[int(fields["id"])] = node
    placed = {n: sum(1 for h in holders.values() if h == n) for n in FIRST_NODES}
    verdicts.add("1 start", len(ledger.answered_deposits) == len(accounts) and all(placed.values())
                 and all(holders[a] == homes[a] for a in accounts),
                 f"{len(FIRST_NODES)} nodes, {len(ledger.answered_deposits)} of {len(accounts)} accounts opened, "
                 f"total {sum(ledger.deposits.values())}, on nodes {placed}", began)

    # Accounts nothing messages after they set a timer, so only a wake can fire it.
    tail = accounts[-3 * QUIET * 2:]
    quiet_kill = [a for a in tail if homes[a] == VICTIM][:QUIET]
    quiet_restart = [a for a in tail if homes[a] != VICTIM][:QUIET]
    quiet = set(quiet_kill) | set(quiet_restart)
    busy = [a for a in accounts if a not in quiet and a not in tail]

    # ---- 2 and 3. Transfers, with a kill in the middle ----
    began = time.time()
    next_id = [1000]
    ids = iter(range(1000, 1000 + args.transfers))
    plan = {}
    for id_ in range(1000, 1000 + args.transfers):
        source, target = rng.sample(busy, 2)
        # Now and then more than any account holds, which the account declines.
        amount = 10_000_000 if id_ % 97 == 0 else rng.randint(1, 50)
        plan[id_] = (source, target, amount, id_ % 20 == 0, id_ % 10 == 3, id_ % 13 == 0)
    id_lock = threading.Lock()
    pace = {"next": time.time()}
    done_at = []
    done_lock = threading.Lock()

    # A worker that hears no answer puts the work back and takes other work, so a call to a dead node's account holds a worker
    # for one timeout and no longer. With `--call-timeout-ms 0`, it holds one for as long as the node's budget, as in `apps/bank`.
    again_later = collections.deque()

    def worker(seed):
        random.seed(seed)
        while True:
            wait = 0
            with id_lock:
                # New work first: most of what is in `again_later` during a lease gap is on the dead node's accounts, and
                # taking it first would put every worker back on them.
                id_, step = next(ids, None), "transfer"
                if id_ is not None:
                    wait = pace["next"] - time.time()
                    pace["next"] = max(pace["next"], time.time()) + 1 / RATE_PER_SECOND
                elif again_later and again_later[0][0] <= time.time():
                    _, id_, step = again_later.popleft()
            if id_ is None:
                with done_lock:
                    if len(done_at) >= args.transfers:
                        return
                time.sleep(0.05)
                continue
            if wait > 0:
                time.sleep(wait)
            source, target, amount, hold, again, credit_again = plan[id_]
            message = transfer_message(id_, target, amount, CHECK_MS, hold)

            def later(step):
                with id_lock:
                    again_later.append((time.time() + 0.2, id_, step))

            if step == "transfer":
                with ledger.lock:
                    ledger.transfers[id_] = (source, target, amount, hold)
                reply = client.attempt(actor_of(source), message)
                if reply is None:
                    later("transfer")
                    continue
                with ledger.lock:
                    ledger.answered[id_] = reply
                step = "again"
            if step == "again" and again:
                reply = client.attempt(actor_of(source), message)
                if reply is None:
                    later("again")
                    continue
                with ledger.lock:
                    ledger.repeats_sent += 1
                    ledger.repeats_said_repeat += reply.startswith("repeat")
            if credit_again and not hold and ledger.state_of(id_) == "applied":
                if client.attempt(actor_of(target), f"credit {id_} {actor_of(source)} {amount}") is None:
                    later("credit")
                    continue
                with ledger.lock:
                    ledger.credit_repeats += 1
            with done_lock:
                done_at.append((time.time(), id_))

    next_id[0] = 1000 + args.transfers
    workers = [threading.Thread(target=worker, args=(args.seed + i,)) for i in range(16)]
    for w in workers:
        w.start()

    def finished():
        with done_lock:
            return len(done_at)

    # Probes that run across the kill: reads of accounts on the nodes that stay, and of a few on the node that dies.
    healthy = [a for a in busy if homes[a] != VICTIM][:12]
    victims = [a for a in busy if homes[a] == VICTIM][:3]
    probes_stop = threading.Event()

    def probe(part, who):
        def work():
            while not probes_stop.is_set():
                for a in part:
                    via = random.choice([n for n in started.ports if n != VICTIM])
                    client.attempt(actor_of(a), "balance", via=via, who=who)
                    time.sleep(0.05)
        return work

    probers = [threading.Thread(target=job) for job in
               (probe(healthy[::2], "healthy"), probe(healthy[1::2], "healthy"), probe(victims, "victim"))]
    for p in probers:
        p.start()

    # Timers on the node about to die, on actors nothing will message again.
    wait_until(120, lambda: finished() >= args.transfers * QUIET_TIMERS_AT)
    quiet_ids = {}
    due_soon = quiet_kill[:2]
    for a in quiet_kill[2:]:
        id_ = next_id[0]
        next_id[0] += 1
        transfer(client, ledger, id_, a, busy[a % len(busy)], 5, QUIET_KILL_CHECK_MS, False, via=VICTIM)
        quiet_ids[id_] = a
    wait_until(120, lambda: finished() >= args.transfers * KILL_AT)
    due_while_dead = {}
    for a in due_soon:
        id_ = next_id[0]
        next_id[0] += 1
        transfer(client, ledger, id_, a, busy[a % len(busy)], 5, DUE_WHILE_DEAD_CHECK_MS, False, via=VICTIM)
        quiet_ids[id_] = a
        due_while_dead[id_] = a
    # Their `Response`s, so that nothing is still on its way to the account when it loses its node.
    time.sleep(1)
    answered_before = finished()
    scanner = json.loads(started.get_object("wake/scanner.json"))
    killed_at = time.time()
    status = started.kill(VICTIM)
    say(f"       SIGKILL node {VICTIM}: exit status {status}, after {answered_before} of {args.transfers} transfers, "
        f"scanner record {scanner}")
    for w in workers:
        w.join()
    answered_after = sum(1 for at, _ in done_at if at > killed_at)
    probes_stop.wait(max(0.0, killed_at + PROBE_AFTER_KILL_S - time.time()))
    probes_stop.set()
    for p in probers:
        p.join()
    lease_gap(client, out, killed_at, homes)
    all_answered = len(ledger.answered) == len(ledger.transfers)

    # Which nodes each side ran on, from the logs: a repeat logs nothing, and the last run is the one kept.
    ran_out, ran_in = {}, {}
    for node, kind, fields in events(out):
        if kind == "transfer":
            ran_out[int(fields["id"])] = node
        elif kind == "credit":
            ran_in[int(fields["id"])] = node
    crossing = sum(1 for id_, node in ran_out.items() if id_ in ran_in and ran_in[id_] != node)
    verdicts.add("2 transfers", all_answered and crossing > 0,
                 f"{len(ledger.answered)} of {len(ledger.transfers)} answered, "
                 f"{sum(1 for i in ledger.answered if ledger.state_of(i) == 'declined')} declined, "
                 f"{crossing} of {len(ran_in)} credits ran on another node than their debit (logs), "
                 f"{ledger.repeats_sent} repeated transfers, {ledger.credit_repeats} repeated credits", began)

    moved = {}
    for node, kind, fields in events(out):
        if kind in ("transfer", "credit") and node != VICTIM:
            moved.setdefault(fields["account"], node)
    on_victim = {fields["account"] for node, kind, fields in events(out) if node == VICTIM and kind == "deposit"}
    moved_on = sorted(a for a in on_victim if a in moved)
    verdicts.add("3 kill", status == -signal.SIGKILL and answered_after > 0 and len(moved_on) > 0,
                 f"node {VICTIM} killed, {answered_after} transfers answered after the kill, "
                 f"{len(moved_on)} of {len(on_victim)} of its accounts ran on other nodes, "
                 f"client saw {dict(sorted(client.counts.items()))}", began)

    # ---- 4. Timers ----
    began = time.time()
    # Nothing here sends an account a message: this looks at the logs alone.
    every_id = set(ledger.transfers)
    applied = {i for i in every_id if ledger.state_of(i) == "applied"}
    fired_ids = lambda: {int(f["id"]) for f in fired_events(out)}
    wait_until(max(CHECK_MS, QUIET_KILL_CHECK_MS) / 1000 + 90, lambda: applied <= fired_ids())
    fired = fired_events(out)
    seen = {int(f["id"]) for f in fired}
    moved_timers = [f for f in fired if int(f["set_on"]) == VICTIM and int(f["account"].split("/")[1]) not in quiet]
    elsewhere = [f for f in moved_timers if f["node"] != str(VICTIM)]
    quiet_fired = [f for f in fired if int(f["id"]) in quiet_ids]
    quiet_moved = [f for f in quiet_fired if f["node"] != str(VICTIM)]
    resent = [f for f in fired if f["unfinished"] == "true"]
    held = {i for i, t in ledger.transfers.items() if t[3] and i in applied}
    held_resent = {int(f["id"]) for f in resent} & held
    late = sorted(int(f["late_ms"]) for f in fired) or [0]
    # The claim is that only a wake brought these back. A `Response` handled on another node before the timer
    # fired would have brought the account back by a message, and then this shows nothing.
    messaged = messaged_first(out, quiet_ids, {VICTIM})
    late_dead = sorted(int(f["late_ms"]) for f in quiet_fired if int(f["id"]) in due_while_dead)
    verdicts.add("4 timers", applied <= seen and len({f["id"] for f in quiet_moved}) == len(quiet_ids) > 0
                 and held <= held_resent and not messaged and bool(late_dead) and min(late_dead) > 0,
                 f"{len(applied & seen)} of {len(applied)} transfers' timers fired, "
                 f"{len(quiet_moved)} of {len(quiet_ids)} set on killed node {VICTIM} on actors nothing messaged "
                 f"fired on {sorted({f['node'] for f in quiet_moved})}, {len(messaged)} of them messaged first, "
                 f"{len(due_while_dead)} of those came due while it was dead and fired {late_dead} ms late, "
                 f"{len(elsewhere)} more set on it fired elsewhere, "
                 f"{len(held_resent)} of {len(held)} held credits resent by a timer, "
                 f"{len(resent)} resends in all, lateness p50 {late[len(late) // 2]} ms max {late[-1]} ms", began)

    # ---- 5. Stop everything and read back from the bucket ----
    began = time.time()
    restart_ids = {}
    for a in quiet_restart:
        id_ = next_id[0]
        next_id[0] += 1
        transfer(client, ledger, id_, a, busy[a % len(busy)], 7, DUE_WHILE_DOWN_CHECK_MS, False)
        restart_ids[id_] = a
    due_by = time.time() + DUE_WHILE_DOWN_CHECK_MS / 1000

    def settled():
        dumps = read_all(client, accounts)
        states = [row[2] for _, rows in dumps.values() for row in rows["out"].values()]
        return dumps if all(s != "pending" for s in states) else None

    snapshot = None
    deadline = time.time() + 60
    while snapshot is None and time.time() < deadline:
        snapshot = settled()
        if snapshot is None:
            time.sleep(1)
    last_snapshot = snapshot if snapshot is not None else read_all(client, accounts)
    balances_before = {a: last_snapshot[a][0] for a in accounts}
    say(f"       before the stop: settled {snapshot is not None}, total {sum(balances_before.values())}")
    survivors = list(started.procs)
    statuses = [started.kill(node) for node in survivors]
    for node in FIRST_NODES:
        started.delete_disk(node)
    objects = started.objects()
    say(f"       SIGKILL nodes {survivors}: exit statuses {statuses}. Their disks are deleted. "
        f"The bucket holds {len(objects)} objects, {sum(1 for k in objects if k.startswith('wake/'))} under wake/.")
    if args.sabotage == "wipe-bucket":
        # The control for "from the bucket alone": with its rows gone, the same read-back must fail.
        # `run_machines.py` drives this function with no `--store`, and runs on S3.
        if getattr(args, "store", "s3") == "postgres":
            started.psql("DELETE FROM objects")
            say(f"       SABOTAGE: emptied the objects table, {len(objects)} rows, leases included")
        else:
            kept = [k for k in objects if not k.startswith("nodes/")]
            for key in kept:
                started.delete_object(key)
            say(f"       SABOTAGE: deleted {len(kept)} objects from the bucket, all but the leases")
    # No node runs until these timers are past due.
    down_s = max(0.0, due_by + 1 - time.time())
    fired_before_stop = {int(f["id"]) for f in fired_events(out)} & set(restart_ids)
    say(f"       no node running for {down_s:.1f} s more, past the deadline of {len(restart_ids)} timers, "
        f"{len(fired_before_stop)} of which fired before the stop")
    time.sleep(down_s)
    for node in NEW_NODES:
        started.start_node(exe, node, node_sabotage(args))
    for node in NEW_NODES:
        started.wait_for_lease(node)
    # Nothing messages these accounts until their timers have fired.
    new_nodes = {str(n) for n in NEW_NODES}
    limit_s = 90
    wait_until(limit_s, lambda: set(restart_ids) <= {int(f["id"]) for f in fired_events(out) if f["node"] in new_nodes})
    on_new = {int(f["id"]) for f in fired_events(out) if f["node"] in new_nodes}
    restart_fired = set(restart_ids) & on_new
    restart_messaged = messaged_first(out, restart_ids, set(FIRST_NODES))
    late_down = sorted(int(f["late_ms"]) for f in fired_events(out) if int(f["id"]) in restart_fired)
    # Timers left behind may still run here, so wait for them too before the rows are read.
    def done():
        dumps = read_all(client, accounts)
        pending = sum(1 for _, rows in dumps.values() for row in rows["out"].values() if row[2] == "pending")
        unfinished = 0
        for _, rows in dumps.values():
            for id_, row in rows["out"].items():
                if row[2] == "declined":
                    continue
                fired_row = rows["fired"].get(id_)
                if fired_row is None or int(fired_row[0]) != int(fired_row[2]) + 1:
                    unfinished += 1
        return dumps if pending == 0 and unfinished == 0 else None

    final = None
    deadline = time.time() + 60
    while final is None and time.time() < deadline:
        final = done()
        if final is None:
            time.sleep(2)
    settled_at_end = final is not None
    if final is None:
        final = read_all(client, accounts)
    balances_after = {a: final[a][0] for a in accounts}
    changed = [a for a in accounts if balances_after[a] != balances_before[a]]
    by_new = sorted(f["node"] for f in fired_events(out) if int(f["id"]) in restart_fired)
    loads = {}
    for node, kind, _ in events(out):
        if kind == "load" and node in NEW_NODES:
            loads[node] = loads.get(node, 0) + 1
    verdicts.add("5 restart from the bucket", len(restart_fired) == len(restart_ids) and not changed and settled_at_end
                 and not restart_messaged and not fired_before_stop,
                 f"{len(NEW_NODES)} new nodes on empty disks read {len(final)} accounts, "
                 f"{len(accounts) - len(changed)} of {len(accounts)} balances as before the stop, "
                 f"{len(restart_fired)} of {len(restart_ids)} timers due while nothing ran fired with "
                 f"{len(restart_messaged)} messaged first, {late_down} ms late, "
                 f"on nodes {sorted(set(by_new))}, loads by new node {dict(sorted(loads.items()))}", began)

    # ---- 6. Check ----
    began = time.time()
    total = sum(balances_after.values())
    want_total = sum(ledger.deposits.values())
    verdicts.add("6a total money", total == want_total, f"{total}, and {want_total} went in", began)

    expected = dict(ledger.deposits)
    for id_, (source, target, amount, _) in ledger.transfers.items():
        if ledger.state_of(id_) == "applied":
            expected[source] -= amount
            expected[target] += amount
    wrong = {a: (balances_after[a], expected[a]) for a in accounts if balances_after[a] != expected[a]}
    verdicts.add("6b each balance against the ledger", not wrong,
                 f"{len(accounts) - len(wrong)} of {len(accounts)} right" + (f", wrong (have, want): {list(wrong.items())[:5]}" if wrong else ""), began)

    twice_in, missing_out, missing_in, stray_in, unsettled = [], [], [], [], []
    whole = 0
    for id_, (source, target, amount, _) in ledger.transfers.items():
        row = final[source][1]["out"].get(id_)
        if row is None:
            missing_out.append(id_)
            continue
        if ledger.state_of(id_) == "declined":
            if id_ in final[target][1]["in"]:
                stray_in.append(id_)
            continue
        credit_row = final[target][1]["in"].get(id_)
        if credit_row is None:
            missing_in.append(id_)
        elif int(credit_row[2]) != 1 or int(credit_row[1]) != amount:
            twice_in.append(id_)
        else:
            whole += 1
        if row[2] != "settled":
            unsettled.append(id_)
    every_in = [id_ for _, rows in final.values() for id_ in rows["in"]]
    wrong_place = [id_ for id_ in every_in if id_ not in ledger.transfers or every_in.count(id_) != 1]
    applied_count = sum(1 for i in ledger.transfers if ledger.state_of(i) == "applied")
    cross = 0
    for id_ in ledger.transfers:
        source, target, _, _ = ledger.transfers[id_]
        out_row, in_row = final[source][1]["out"].get(id_), final[target][1]["in"].get(id_)
        if out_row and in_row and out_row[3] != in_row[3]:
            cross += 1
    bad = missing_out or missing_in or twice_in or stray_in or unsettled or wrong_place
    verdicts.add("6c each transfer once on both sides", not bad and ledger.repeats_said_repeat == ledger.repeats_sent,
                 f"{whole} of {applied_count} applied transfers have one debit and "
                 f"one credit, {cross} on different nodes (rows), "
                 f"{ledger.repeats_said_repeat} of {ledger.repeats_sent} repeated transfers did nothing, "
                 f"{ledger.credit_repeats} repeated credits sent; "
                 f"missing debits {len(missing_out)}, missing credits {len(missing_in)}, applied more than once {len(twice_in)}, "
                 f"credits for declined {len(stray_in)}, not settled {len(unsettled)}, misplaced {len(wrong_place)}", began)

    lost_transfers = [i for i in ledger.answered if i not in final[ledger.transfers[i][0]][1]["out"]]
    lost_deposits = [a for a in ledger.answered_deposits if a not in final[a][1]["dep"]]
    verdicts.add("6d every answered write is still there", not lost_transfers and not lost_deposits,
                 f"{len(ledger.answered)} answered transfers and {len(ledger.answered_deposits)} answered deposits read "
                 f"back, lost {len(lost_transfers)} and {len(lost_deposits)}", began)

    no_row = [i for i in applied_ids(ledger) if i not in final[ledger.transfers[i][0]][1]["fired"]]
    verdicts.add("6e every timer's firing is in the bucket", not no_row,
                 f"{applied_count - len(no_row)} of {applied_count} transfers have a fired row", began)

    # ---- What the nodes counted ----
    keys = sorted(last_counts(out))
    for node in keys:
        say(f"       counters node {node}: {last_counts(out)[node]}")
    failed = {}
    for _, kind, f in events(out):
        if kind == "response_failed":
            failed[f["why"].split(":")[0]] = failed.get(f["why"].split(":")[0], 0) + 1
    say(f"       credit requests whose Response said they failed: {dict(sorted(failed.items()))}. "
        "A node that stops by itself exits with status 3, and this run doesn't look for that, so that line of apps/bank has no match here")
    say(f"       client, whole run: {dict(sorted(client.counts.items()))}")
    return verdicts


def lease_gap(client, out, killed_at, homes):
    """What happened around the kill, second by second, from the nodes' logs and from what each call heard."""
    first, last = -PROBE_BEFORE_KILL_S, PROBE_AFTER_KILL_S
    with client.lock:
        calls = list(client.calls)
    logged = [(node, int(f["at"]) / 1000 - killed_at) for node, _, f in events(out) if "at" in f]
    survivors = sorted({node for node, _ in logged if node != VICTIM})

    def ended_in(second, match):
        return [c for c in calls if second <= c[1] - killed_at < second + 1 and match(c)]

    def workers_in_call(moment, on_victim):
        return sum(1 for c in calls if c[5] == "worker" and c[0] <= moment < c[1] and (homes[c[2]] == VICTIM) == on_victim)

    rows = ["second after kill | handler events on " + ", ".join(f"node {n}" for n in survivors)
            + " | worker calls answered: healthy / victim's accounts | workers waiting: healthy / victim's"
            + " | healthy probes: answered / not, slowest ms | victim probes: answered / not"]
    for second in range(first, last):
        per_node = [sum(1 for n, at in logged if n == node and second <= at < second + 1) for node in survivors]
        ok_h = ended_in(second, lambda c: c[5] == "worker" and c[4] == "OK" and homes[c[2]] != VICTIM)
        ok_v = ended_in(second, lambda c: c[5] == "worker" and c[4] == "OK" and homes[c[2]] == VICTIM)
        probes = ended_in(second, lambda c: c[5] == "healthy")
        answered = [c for c in probes if c[4] == "OK"]
        slowest = max((int((c[1] - c[0]) * 1000) for c in probes), default=0)
        victim = ended_in(second, lambda c: c[5] == "victim")
        middle = killed_at + second + 0.5
        rows.append(f"{second:+4d} | {per_node} | {len(ok_h)} / {len(ok_v)} | {workers_in_call(middle, False)} / "
                    f"{workers_in_call(middle, True)} | {len(answered)} / {len(probes) - len(answered)}, {slowest} | "
                    f"{sum(1 for c in victim if c[4] == 'OK')} / {sum(1 for c in victim if c[4] != 'OK')}")
    (out / "lease_gap.txt").write_text("\n".join(rows) + "\n")
    (out / "calls.json").write_text(json.dumps({"killed_at": killed_at, "calls": calls}))

    # The load's end would read as quiet, so this looks only as far as the last worker's answer.
    load_ended = max((c[1] - killed_at for c in calls if c[5] == "worker"), default=0.0)

    def longest_quiet(moments):
        moments = sorted(at for at in moments if 0 <= at < load_ended)
        edges = [0.0, *moments, load_ended]
        return max(b - a for a, b in zip(edges, edges[1:]))

    quiet_all = longest_quiet(at for n, at in logged if n in survivors)
    after = [c for c in calls if c[5] == "healthy" and 0 <= c[0] - killed_at < last]
    bad = [c for c in after if c[4] != "OK"]
    slow = max((c[1] - c[0] for c in after), default=0)
    back = min((c[1] - killed_at for c in calls if c[5] == "victim" and c[4] == "OK" and c[0] > killed_at), default=-1.0)
    served = [c for c in calls if c[5] == "worker" and c[4] == "OK" and homes[c[2]] != VICTIM and 0 < c[1] - killed_at < back]
    tenths = [killed_at + t / 10 for t in range(int(back * 10))]
    stuck = sum(workers_in_call(t, True) for t in tenths) / max(1, len(tenths))
    say(f"       lease gap: the victim's first account served again {back:.1f} s after the kill. Until then, longest quiet in the "
        f"survivors' handler logs {quiet_all:.1f} s, {len(served)} worker calls answered on healthy accounts, on average "
        f"{stuck:.1f} of 16 workers waiting on the victim's accounts. Healthy probes after the kill: {len(after) - len(bad)} of "
        f"{len(after)} answered, slowest {slow * 1000:.0f} ms. Table: {out / 'lease_gap.txt'}")


def messaged_first(out, ids, old_nodes):
    """Of these transfers, those whose account handled a `Response` on a new node before its timer fired there."""
    found = set()
    seen_ack = set()
    for node, kind, fields in events(out):
        if "id" not in fields or int(fields["id"]) not in ids or node in old_nodes:
            continue
        if kind in ("response", "response_failed"):
            seen_ack.add((node, fields["id"]))
        elif kind == "fired" and (node, fields["id"]) in seen_ack:
            found.add(int(fields["id"]))
    return found


def node_sabotage(args):
    """What a node runs with. `wipe-bucket` is this script's own."""
    return "none" if args.sabotage == "wipe-bucket" else args.sabotage


def applied_ids(ledger):
    return [i for i in ledger.transfers if ledger.state_of(i) == "applied"]


def main():
    global VICTIM
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--sabotage", default="none", choices=["none", "double-credit", "no-timer", "wipe-bucket"])
    parser.add_argument("--store", default="s3", choices=["s3", "postgres"], help="what the nodes keep their state in")
    parser.add_argument("--postgres-url", help="with --store postgres: the database. Else TEMPERD_POSTGRES_URL, else a container "
                                               "of this script's own")
    parser.add_argument("--postgres-commit", default="local", choices=["local", "on", "off"],
                        help="with --store postgres: synchronous_commit on each connection a node opens")
    parser.add_argument("--accounts", type=int, default=100)
    parser.add_argument("--transfers", type=int, default=1000)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--port", type=int, default=45681)
    parser.add_argument("--victim", type=int, default=VICTIM, choices=FIRST_NODES,
                        help="which node the kill takes. Node 1 is usually the timer scanner, and apps/bank never kills it alone")
    parser.add_argument("--call-timeout-ms", type=int, default=CALL_TIMEOUT_MS,
                        help="how long a call waits. 0 means no timeout, which blocks a worker for the node's budget")
    parser.add_argument("--out", help="where the logs go. A new folder under target/e2e-runs if not given")
    args = parser.parse_args()
    random.seed(args.seed)
    VICTIM = args.victim

    target = Path(os.environ.get("CARGO_TARGET_DIR", HERE / "target"))
    began = time.time()
    built = subprocess.run(["nice", "-n", "10", "cargo", "build", "--release", "--locked", "-j", "12"],
                           cwd=HERE, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    if built.returncode:
        sys.exit(f"the bank did not build:\n{built.stderr}")
    exe = str(target / "release" / "bank-actor")
    label = args.sabotage if args.store == "s3" else f"postgres-{args.sabotage}"
    out = Path(args.out) if args.out else target / "e2e-runs" / f"{time.strftime('%Y%m%d-%H%M%S')}-{label}"
    out.mkdir(parents=True, exist_ok=True)
    say(f"bank-actor end to end, store {args.store}, sabotage {args.sabotage}, {args.accounts} accounts, {args.transfers} transfers, seed {args.seed}, "
        f"call timeout {args.call_timeout_ms} ms, built in {time.time() - began:.1f} s. Logs: {out}")

    url = args.postgres_url or os.environ.get("TEMPERD_POSTGRES_URL") if args.store == "postgres" else None
    started = Started(args.port, out, args.store, url, args.postgres_commit)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("terminated"))
    verdicts = None
    try:
        started.container_up()
        subprocess.run([exe, "certs", "--dir", str(started.scratch / "tls"),
                        "--nodes", ",".join(map(str, FIRST_NODES + NEW_NODES))], check=True)
        verdicts = run(args, started, exe, out)
    finally:
        had_container = started.has_container
        started.remove()
    passed = verdicts.all_passed()
    failed = [name for name, ok in verdicts.lines if not ok]
    say(f"Removed {'container ' + started.container if had_container else 'no container (a Postgres of your own)'}, the nodes and their disks. Whole run {time.time() - began:.1f} s.")
    if args.sabotage != "none":
        say(f"VERDICT: {'PASS, so this sabotage went unnoticed' if passed else 'FAIL, as a sabotaged run should'} "
            f"(sabotage {args.sabotage}; red: {failed})")
    else:
        say(f"VERDICT: {'PASS' if passed else 'FAIL'}" + (f" (red: {failed})" if failed else ""))
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
