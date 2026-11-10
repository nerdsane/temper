#!/usr/bin/env python3
"""Run the `#[actor]` bank with its nodes on three separate machines, and read `run_e2e.py`'s verdicts.

    python3 apps/bank-actor/run_machines.py --name NAME [--seed N] [--victim 1|2|3] [--restart-after-s S]
        [--sabotage double-credit|no-timer|wipe-bucket] [--transfers N] [--kill-at F] [--fault SPEC] [--one-machine]
    python3 apps/bank-actor/run_machines.py --measure --name NAME
    python3 apps/bank-actor/run_machines.py --prepare
    python3 apps/bank-actor/run_machines.py --cleanup

`run_e2e.run` is what drives the load and prints the verdicts, unchanged. This replaces only `Started`: where a node runs, how
it dies and comes back, and where its log is read. So the verdicts here are that script's and not a copy.

Node 1 runs on this machine, node 2 on worker-02, node 3 on worker-03, and LocalStack on this machine. Only this machine can
reach the other two, so it is the hub. Every node is at `127.0.0.1:PORT` on every machine, through ssh forwards:

    1>2  this machine -L 27102 ------------------------------> worker-02 :27102
    1>3  this machine -L 27103 ------------------------------> worker-03 :27103
    2>1  worker-02 :27104 -R ---------------------------------> this machine :27104
    3>1  worker-03 :27104 -R ---------------------------------> this machine :27104
    2>3  worker-02 :27103 -R --> this machine :28103 -L ------> worker-03 :27103
    3>2  worker-03 :27102 -R --> this machine :28102 -L ------> worker-02 :27102
    S3   worker-02 and worker-03 :27100 -R -------------------> this machine :27100
    The client: this machine -L 27202 and 27203 --------------> the client ports of nodes 2 and 3

Each of these is its own ssh process, which is why 2>3 and 3>2 cross the hub on ports of their own: any one direction between
two nodes can be cut or stalled, and the bucket and the client's connections stay out of it.

Unlike `run_e2e.py`, the node killed in the load comes back: the same number, the next boot, the same disk, on its own machine.
Its log is `node-10N.log`, with its `node=N` read as `node=10N`, so that `run_e2e.py`'s "ran elsewhere" means "in another
process" for it. Each machine keeps the log as the node wrote it, in `~/temperd-real-machines/runs/<name>/`.

Every process this starts is recorded in `started.jsonl` with what its command line must contain, and only those are ever
stopped. `--cleanup` stops whatever a crashed run left. A run ends by showing that nothing remains.
"""

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import select
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import run_e2e  # noqa: E402

say = run_e2e.say
INPUTS = Path(os.environ.get("TEMPERD_RM_INPUTS", Path.home() / "temperd-real-machines-inputs"))
STATE = INPUTS / "notes" / "started.jsonl"
HUB = "hub"
# The only machines this may touch. worker-01 and worker-05 must never appear here.
SPOKES = {"worker-02": "workspace-arun-worker-02", "worker-03": "workspace-arun-worker-03"}
SSH_KEY = Path.home() / ".ssh" / "id_ed25519_workspace_peers"
# `~/.ssh/config` multiplexes every session to a workspace over one master, where `ssh -L` hands its forward to the master and
# exits 0, and it asks each session to forward the workspaces daemon's socket, which takes that socket from whoever held it. So
# every ssh here uses this file instead: the same host, user, key and proxy, and neither of those. See `write_ssh_config`.
SSH_CONFIG = INPUTS / "notes" / "ssh_config"
SSH_OPTIONS = ["-F", str(SSH_CONFIG)]
# `-v` because its log is how this knows a forward holds: after a cut, sshd can hold the old port for a moment.
TUNNEL_OPTIONS = ["-v", "-N", "-T", "-o", "ExitOnForwardFailure=yes", "-o", "ServerAliveInterval=5"]
# The forwarded agent has hung every ssh on this machine once. The key above works without it.
SSH_ENV = {k: v for k, v in os.environ.items() if k != "SSH_AUTH_SOCK"}
ROOT = "$HOME/temperd-real-machines"
CONTAINER = "temperd-real-machines-localstack"
# Below Linux's ephemeral range (32768-60999 here): an outgoing connection took 48102 as its own port once, and the tunnel
# that wanted it failed to bind.
S3_PORT = 27100
# Which machine runs each node, and its ports. A node number's last digit picks its machine, so 11, 12 and 13 use the ports
# of 1, 2 and 3 once those are dead.
SEATS = {
    1: (HUB, 27104, 27204),
    2: ("worker-02", 27102, 27202),
    3: ("worker-03", 27103, 27203),
}
ECHO_PORTS = {HUB: 27194, "worker-02": 27192, "worker-03": 27193}
DISK_LIMITS = {"home": 30 * 2**30, "/instance_storage": 100 * 2**30}
LAST_LIFE = 100


def seat(node):
    return SEATS[(node % 100) % 10]


def write_ssh_config():
    """Reads each host's address from `ssh -G`, which connects to nothing, and changes nothing but this run's own file."""
    blocks = []
    for alias in SPOKES.values():
        said = subprocess.run(["ssh", "-G", alias], env=SSH_ENV, capture_output=True, text=True, check=True).stdout
        fields = dict(line.split(" ", 1) for line in said.splitlines() if " " in line)
        blocks.append(f"""Host {alias}
    HostName {fields['hostname']}
    User {fields['user']}
    ProxyCommand workspaces resume-if-paused '%n' '%h' '%p'
    IdentityFile {SSH_KEY}
    IdentitiesOnly yes
    AddressFamily inet
    BatchMode yes
    ConnectTimeout 20
    ServerAliveInterval 30
    ForwardAgent no
    ControlMaster no
    ControlPath none
""")
    SSH_CONFIG.write_text("".join(blocks))


def start_time(pid):
    """A process's start time, which with its pid names it for good. None if it has already ended."""
    try:
        return Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[19]
    except (OSError, IndexError):
        return None


def record(host, pid, what, began=None):
    """`began` is the process's start time, needed from another machine. On this one it is read here."""
    began = start_time(pid) if host == HUB else began
    with open(STATE, "a") as stream:
        stream.write(json.dumps({"host": host, "pid": pid, "began": began, "what": what, "at": time.time()}) + "\n")


class Shell:
    """One long-lived shell on a machine, so a command costs a round trip and not a new ssh connection."""

    def __init__(self, host):
        self.host = host
        argv = ["sh", "-s"] if host == HUB else ["ssh", *SSH_OPTIONS, "-T", SPOKES[host], "exec sh -s"]
        self.proc = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                     env=SSH_ENV, start_new_session=True)
        record(HUB, self.proc.pid, f"shell on {host}")
        self.lock = threading.Lock()
        self.buffer = b""
        self.count = 0

    def run(self, script, timeout=60):
        """What the script printed. Raises if it exits with anything but 0."""
        with self.lock:
            self.count += 1
            marker = f"__done_{os.getpid()}_{self.count}__"
            self.proc.stdin.write(f"{{ {script}\n}} 2>&1; echo {marker} $?\n".encode())
            self.proc.stdin.flush()
            deadline = time.time() + timeout
            pattern = re.compile(rf"{marker} (\d+)\n".encode())
            while True:
                found = pattern.search(self.buffer)
                if found:
                    out, self.buffer = self.buffer[:found.start()], self.buffer[found.end():]
                    if found.group(1) != b"0":
                        raise RuntimeError(f"on {self.host}: exit {found.group(1).decode()}: {script[:200]}: {out.decode()[-500:]}")
                    return out.decode()
                left = deadline - time.time()
                if left <= 0:
                    raise TimeoutError(f"on {self.host}, no answer in {timeout} s: {script[:200]}")
                ready, _, _ = select.select([self.proc.stdout], [], [], left)
                if ready:
                    chunk = os.read(self.proc.stdout.fileno(), 65536)
                    if not chunk:
                        raise RuntimeError(f"the shell on {self.host} ended: {self.buffer[-500:]!r}")
                    self.buffer += chunk

    def close(self):
        try:
            self.proc.stdin.close()
            self.proc.wait(timeout=5)
        except (OSError, subprocess.TimeoutExpired):
            self.proc.kill()
            self.proc.wait()


class Tunnel:
    """One ssh process holding one forward on loopback."""

    def __init__(self, name, kind, host, listen, to, out):
        self.name, self.kind, self.host, self.listen, self.to = name, kind, host, listen, to
        self.log = out / "tunnels" / f"{name.replace('>', '-to-').replace('@', '-at-')}.log"
        self.proc = None
        self.proxies = []

    def argv(self):
        forward = f"127.0.0.1:{self.listen}:127.0.0.1:{self.to}"
        return ["ssh", *SSH_OPTIONS, *TUNNEL_OPTIONS, f"-{self.kind}", forward, SPOKES[self.host]]

    def holds(self):
        """ssh has said so in this start's part of its log."""
        text = self.log.read_text(errors="replace").rsplit("--- start", 1)[1]
        if self.kind == "L":
            return f"Local forwarding listening on 127.0.0.1 port {self.listen}" in text
        return f"remote forward success for: listen 127.0.0.1:{self.listen}" in text

    def start(self):
        self.log.parent.mkdir(exist_ok=True)
        stream = open(self.log, "a")
        stream.write(f"--- start {time.time()}\n")
        stream.flush()
        self.proc = subprocess.Popen(self.argv(), env=SSH_ENV, stdin=subprocess.DEVNULL, stdout=stream, stderr=stream,
                                     start_new_session=True)
        stream.close()
        record(HUB, self.proc.pid, f"tunnel {self.name}")

    def children(self):
        """The ProxyCommand ssh runs through, which is what holds the socket."""
        try:
            with open(f"/proc/{self.proc.pid}/task/{self.proc.pid}/children") as stream:
                return [int(p) for p in stream.read().split()]
        except OSError:
            return []

    def note_proxies(self):
        self.proxies = [(pid, start_time(pid)) for pid in self.children()]
        for pid, _ in self.proxies:
            record(HUB, pid, f"the proxy of tunnel {self.name}")

    def stop(self):
        """SIGKILL, and the proxy too: it outlives its ssh and holds the socket, so with it alive nothing downstream hears of
        this and the far end's listener stays."""
        if self.proc and self.proc.poll() is None:
            if not self.proxies:  # a start that failed part-way never noted them
                self.note_proxies()
            self.proc.send_signal(signal.SIGCONT)
            self.proc.kill()
        for pid, began in self.proxies:
            if began and start_time(pid) == began:
                os.kill(pid, signal.SIGKILL)
        self.proxies = []
        if self.proc:
            self.proc.wait()


class Machines:
    """A shell on each machine and the checks that take one."""

    def __init__(self, one_machine=False):
        self.one_machine = one_machine
        self.hosts = [HUB] if one_machine else [HUB, *SPOKES]
        self.shells = {host: Shell(host) for host in self.hosts}
        self.home = {host: self.shells[host].run("echo $HOME").strip() for host in self.hosts}

    def run(self, host, script, timeout=60):
        return self.shells[host].run(script, timeout)

    def began(self, host, pid):
        said = self.run(host, f"awk '{{print $22}}' /proc/{pid}/stat 2>/dev/null || true").strip()
        return said or None

    def disks(self):
        """Stops the run if a machine is short of disk, as the brief says."""
        low = []
        lines = []
        for host in self.hosts:
            out = self.run(host, "df -B1 --output=avail $HOME | tail -1; df -B1 --output=avail /instance_storage | tail -1; uptime")
            home, storage, load = out.strip().split("\n")
            lines.append(f"{host}: ~ {int(home) / 2**30:.0f} GB, /instance_storage {int(storage) / 2**30:.0f} GB, {load.split('load average:')[1].strip()}")
            if int(home) < DISK_LIMITS["home"] or int(storage) < DISK_LIMITS["/instance_storage"]:
                low.append(host)
        say("       machines: " + "; ".join(lines))
        if low:
            sys.exit(f"disk is short on {low}: stopping, as the brief says")

    def listening(self, host, ports):
        """Which of these ports something listens on, on that machine. Reads /proc, so it binds nothing."""
        out = self.run(host, "cat /proc/net/tcp /proc/net/tcp6 2>/dev/null")
        open_ports = set()
        for line in out.splitlines()[1:]:
            words = line.split()
            if len(words) > 3 and words[3] == "0A":
                open_ports.add(int(words[1].rsplit(":", 1)[1], 16))
        return open_ports & set(ports)

    def clocks(self, samples=40):
        """Each machine's wall clock against this one, from the sample with the shortest round trip. An offset is good to half
        that round trip."""
        found = {}
        for host in self.hosts:
            best = None
            for _ in range(samples):
                began = time.time()
                said = float(self.run(host, "date +%s.%N"))
                ended = time.time()
                if best is None or ended - began < best[1]:
                    best = (said - (began + ended) / 2, ended - began)
            found[host] = {"offset_ms": round(best[0] * 1000, 2), "within_ms": round(best[1] * 500, 2)}
        return found

    def close(self):
        for shell in self.shells.values():
            shell.close()


class Life:
    """One run of one node on its machine."""

    def __init__(self, host, name, wrapper, pid, directory):
        self.host, self.name, self.wrapper, self.pid, self.directory = host, name, wrapper, pid, directory
        self.tail, self.mirror = None, None
        # How much of its log has reached this machine's copy, before any rewriting.
        self.copied = 0


class OnMachines(run_e2e.Started):
    """`run_e2e.Started`, with each node on its own machine."""

    def __init__(self, args, machines, out):
        super().__init__(S3_PORT, out)
        self.args = args
        self.machines = machines
        self.container = CONTAINER
        self.run_name = args.name
        self.lives = {}
        self.tunnels = {}
        self.restart_after_s = args.restart_after_s
        self.restart_thread = None
        self.kills = 0
        self.timeline = {}
        self.probes = None
        self.home_of_run = {host: f"{machines.home[host]}/temperd-real-machines/runs/{args.name}" for host in machines.hosts}
        self.exe = {}
        self.helpers = []
        self.lag_seen = 0

    # ---- Starting things ----

    def container_up(self):
        subprocess.run(["docker", "rm", "-f", CONTAINER], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        super().container_up()

    def host_of(self, node):
        return HUB if self.machines.one_machine else seat(node)[0]

    def prepare_hosts(self, exe_path, tls_dir):
        digest = sha256(exe_path)
        for host in self.machines.hosts:
            self.exe[host] = f"{self.machines.home[host]}/temperd-real-machines/bin/bank-actor-{digest[:12]}"
            directory = self.home_of_run[host]
            self.machines.run(host, f"mkdir -p '{directory}/tls' && chmod 700 '{directory}/tls'")
        for path in sorted(Path(tls_dir).iterdir()):
            hosts = self.machines.hosts
            node = re.match(r"node-(\d+)\.", path.name)
            if node:
                hosts = [self.host_of(int(node.group(1)))]
            blob = base64.b64encode(path.read_bytes()).decode()
            for host in hosts:
                self.machines.run(host, f"printf %s '{blob}' | base64 -d > '{self.home_of_run[host]}/tls/{path.name}' && "
                                        f"chmod 600 '{self.home_of_run[host]}/tls/{path.name}'")

    def open_tunnels(self):
        if self.machines.one_machine:
            return
        wanted = [
            ("1>2", "L", "worker-02", 27102, 27102),
            ("1>3", "L", "worker-03", 27103, 27103),
            ("2>3.hub", "L", "worker-03", 28103, 27103),
            ("3>2.hub", "L", "worker-02", 28102, 27102),
            ("client@2", "L", "worker-02", 27202, 27202),
            ("client@3", "L", "worker-03", 27203, 27203),
            ("2>1", "R", "worker-02", 27104, 27104),
            ("3>1", "R", "worker-03", 27104, 27104),
            ("2>3", "R", "worker-02", 27103, 28103),
            ("3>2", "R", "worker-03", 27102, 28102),
            ("s3@2", "R", "worker-02", S3_PORT, S3_PORT),
            ("s3@3", "R", "worker-03", S3_PORT, S3_PORT),
        ]
        if self.args.echo:
            wanted += echo_tunnels()
        began = time.time()
        for name, kind, host, listen, to in wanted:
            self.tunnels[name] = Tunnel(name, kind, host, listen, to, self.out)
            self.tunnels[name].start()
        for tunnel in self.tunnels.values():
            self.wait_for_tunnel(tunnel)
        say(f"       {len(self.tunnels)} tunnels up in {time.time() - began:.1f} s, on loopback only")

    def wait_for_tunnel(self, tunnel, limit_s=60):
        deadline = time.time() + limit_s
        while time.time() < deadline:
            if tunnel.proc.poll() is not None:
                raise RuntimeError(f"tunnel {tunnel.name} exited {tunnel.proc.returncode}: {tunnel.log.read_text()[-400:]}")
            if tunnel.holds():
                tunnel.note_proxies()
                return
            time.sleep(0.1)
        raise RuntimeError(f"tunnel {tunnel.name} did not start listening")

    def launch(self, host, name, argv):
        """Starts a command on a machine, apart from this script and from the shell. Its log, pid and how it ended are files
        beside each other. Returns the pids of the wrapper and the command."""
        directory = self.home_of_run[host]
        quoted = " ".join(f"'{a}'" for a in argv)
        launcher = f"{self.machines.home[host]}/temperd-real-machines/bin/launch.sh"
        wrapper = int(self.machines.run(
            host, f"setsid nohup sh '{launcher}' '{directory}' '{name}' {quoted} >/dev/null 2>&1 </dev/null & echo $!").strip())
        record(host, wrapper, f"wrapper of {name}", self.machines.began(host, wrapper))
        deadline = time.time() + 20
        while time.time() < deadline:
            said = self.machines.run(host, f"cat '{directory}/{name}.pid' 2>/dev/null || true").strip()
            if said:
                record(host, int(said), name, self.machines.began(host, int(said)))
                if not name.startswith("node-"):
                    self.helpers.append((host, int(said)))
                return wrapper, int(said)
            time.sleep(0.05)
        raise RuntimeError(f"{name} on {host} did not start")

    def start_node(self, exe, node, sabotage):
        self.start_life(node, node, 1, sabotage)
        self.wait_ready(node)

    def start_life(self, label, node, boot, sabotage):
        """`label` is the node's name in this script's logs, and `node` its number."""
        host = self.host_of(node)
        _, port, client_port = seat(node)
        directory = self.home_of_run[host]
        root = f"{directory}/root-{node}"
        name = f"node-{label}"
        self.machines.run(host, f"mkdir -p '{root}'")
        argv = ["env", "-u", "SSH_AUTH_SOCK", "AWS_ACCESS_KEY_ID=test", "AWS_SECRET_ACCESS_KEY=test", "AWS_REGION=us-east-1",
                "AWS_EC2_METADATA_DISABLED=true", "AWS_CONFIG_FILE=/dev/null", "AWS_SHARED_CREDENTIALS_FILE=/dev/null",
                self.exe[host], "node", "--node", str(node), "--boot", str(boot), "--root", root, "--bucket", run_e2e.BUCKET,
                "--s3-endpoint", self.endpoint, "--tls-dir", f"{directory}/tls", "--sabotage", sabotage,
                "--port", str(port), "--client-port", str(client_port), *run_e2e.FAST_SCAN]
        wrapper, pid = self.launch(host, name, argv)
        log = f"{directory}/{name}.log"
        tail = ["tail", f"--pid={wrapper}", "-c", "+1", "-F", log]
        argv = tail if host == HUB else ["ssh", *SSH_OPTIONS, "-T", SPOKES[host], "exec " + " ".join(tail)]
        follower = subprocess.Popen(argv, env=SSH_ENV, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                    stderr=subprocess.DEVNULL, start_new_session=True)
        record(HUB, follower.pid, f"follower of {name}")
        life = Life(host, name, wrapper, pid, directory)
        life.tail = follower
        life.mirror = threading.Thread(target=copy_log, args=(follower.stdout, self.out / f"{name}.log", node, label, life), daemon=True)
        life.mirror.start()
        self.lives[label] = life
        self.procs[label] = life

    def wait_ready(self, label):
        life = self.lives[label]
        log = self.out / f"{life.name}.log"
        deadline = time.time() + 60
        while time.time() < deadline:
            found = re.search(r"READY .*client_port=(\d+)", log.read_text()) if log.exists() else None
            if found:
                # A new dictionary, so that a thread going through the old one is not disturbed.
                self.ports = {**self.ports, label: int(found.group(1))}
                return
            if not self.machines.run(life.host, f"test -d /proc/{life.pid} && echo up || true").strip():
                raise RuntimeError(f"{life.name} exited at start:\n{log.read_text() if log.exists() else ''}")
            time.sleep(0.05)
        raise RuntimeError(f"{life.name} did not start")

    # ---- Ending things ----

    def kill(self, node):
        """SIGKILL on the node's own machine. The first kill of a run is the one in the load, and that node comes back."""
        self.kills += 1
        first = self.kills == 1
        if not first and self.restart_thread:
            self.restart_thread.join()
        if not first and self.probes:
            self.probes.stop()
        life = self.lives[node]
        self.ports = {k: v for k, v in self.ports.items() if k != node}
        began = time.time()
        said = self.machines.run(life.host, f"date +%s%3N; kill -9 {life.pid}; date +%s%3N").split()
        if first:
            self.timeline.update(kill_driver=began, kill_on_its_machine_ms=int(said[1]), victim=node, victim_host=life.host)
            if self.restart_after_s >= 0:
                self.restart_thread = threading.Thread(target=self.come_back, args=(node, began), daemon=True)
                self.restart_thread.start()
        status = self.wait_status(life)
        life.mirror.join(timeout=10)
        life.tail.terminate()
        life.tail.wait()
        self.procs.pop(node, None)
        self.lives.pop(node, None)
        return -signal.SIGKILL if status == 128 + signal.SIGKILL else status

    def catch_up(self):
        """Waits for this machine's copy of each log to hold what the node had written when this was called. A reply can reach
        the client before its node's log line does, and `run_e2e.py` reads the log right after the reply."""
        for life in list(self.lives.values()):
            try:
                size = int(self.machines.run(life.host, f"stat -c %s '{life.directory}/{life.name}.log' 2>/dev/null || echo 0").strip())
            except (RuntimeError, TimeoutError, ValueError):
                continue
            deadline = time.time() + 5
            while life.copied < size and life.mirror.is_alive() and time.time() < deadline:
                time.sleep(0.005)
            if life.copied < size and life.mirror.is_alive():
                self.lag_seen += 1
                say(f"       LOG LAG: {life.name} copied {life.copied} of {size} bytes after 5 s")

    def wait_status(self, life):
        path = f"{life.directory}/{life.name}.status"
        deadline = time.time() + 30
        while time.time() < deadline:
            said = self.machines.run(life.host, f"cat '{path}' 2>/dev/null || true").strip()
            if said:
                return int(said)
            time.sleep(0.05)
        raise RuntimeError(f"{life.name} did not end")

    def come_back(self, node, killed_at):
        """The same node, its next boot, its own disk."""
        time.sleep(max(0.0, killed_at + self.restart_after_s - time.time()))
        label = LAST_LIFE + node
        began = time.time()
        self.start_life(label, node, 2, run_e2e.node_sabotage(self.args))
        self.wait_ready(label)
        ready = time.time()
        self.timeline.update(restart_began_driver=began, restart_ready_driver=ready, restart_label=label)
        deadline = time.time() + 60
        while time.time() < deadline:
            try:
                lease = json.loads(self.get_object(f"nodes/{node}.json"))
                if lease["holder"]["boot"] == 2:
                    self.timeline.update(restart_lease_driver=time.time())
                    break
            except OSError:
                pass
            time.sleep(0.02)
        say(f"       node {node} restarted, as {label} in the logs: began {began - killed_at:.1f} s after the kill, READY after "
            f"{ready - killed_at:.1f} s, its lease after {self.timeline.get('restart_lease_driver', 0) - killed_at:.1f} s")

    def delete_disk(self, node):
        host = self.host_of(node)
        root = f"{self.home_of_run[host]}/root-{node}"
        self.machines.run(host, f"rm -rf '{root}' && test ! -e '{root}'")

    def remove(self):
        if self.restart_thread:
            self.restart_thread.join(timeout=70)
        if self.probes:
            self.probes.stop()
        for label in list(self.lives):
            life = self.lives.pop(label)
            try:
                self.machines.run(life.host, f"kill -9 {life.pid} 2>/dev/null || true")
                life.mirror.join(timeout=5)
            finally:
                life.tail.terminate()
                life.tail.wait()
        self.procs.clear()
        for host, pid in self.helpers:
            self.machines.run(host, f"kill -9 {pid} 2>/dev/null || true")
        for tunnel in self.tunnels.values():
            tunnel.stop()
        if self.has_container:
            with open(self.out / "localstack.log", "w") as stream:
                subprocess.run(["docker", "logs", "--timestamps", self.container], stdout=stream, stderr=subprocess.STDOUT)
            subprocess.run(["docker", "rm", "-f", self.container], stdout=subprocess.DEVNULL)
            self.has_container = False
        for host in self.machines.hosts:
            directory = self.home_of_run[host]
            self.machines.run(host, f"rm -rf '{directory}'/root-* '{directory}/tls'")
        shutil.rmtree(self.scratch, ignore_errors=True)


def copy_log(stream, path, node, label, life):
    """This machine's copy of a node's log, line by line. Only whole lines reach it, so a reader never sees half of one."""
    with open(path, "ab") as copy:
        for line in stream:
            size = len(line)
            if label != node:
                line = re.sub(rb"\bnode=%d\b" % node, b"node=%d" % label, line)
            copy.write(line)
            copy.flush()
            life.copied += size


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


# ---- Getting the binary and the helpers onto the machines ----

LAUNCH_SH = r"""#!/bin/sh
# launch.sh DIR NAME COMMAND...: its output in DIR/NAME.log, its pid in DIR/NAME.pid, and how it ended in DIR/NAME.status.
dir=$1
name=$2
shift 2
ulimit -Sn 524288
"$@" > "$dir/$name.log" 2>&1 < /dev/null &
pid=$!
echo $pid > "$dir/$name.pid"
wait $pid
echo $? > "$dir/$name.status"
"""

RTT_PY = r"""#!/usr/bin/env python3
# rtt.py echo PORT | rtt.py client PORT COUNT GAP_S | rtt.py s3 URL COUNT
import json, socket, sys, threading, time, urllib.request
mode = sys.argv[1]
def serve(conn):
    with conn:
        conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        while True:
            data = conn.recv(4096)
            if not data:
                return
            conn.sendall(data)
if mode == "echo":
    with socket.socket() as listener:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.bind(("127.0.0.1", int(sys.argv[2])))
        listener.listen()
        while True:
            threading.Thread(target=serve, args=(listener.accept()[0],), daemon=True).start()
elif mode == "client":
    port, count, gap = int(sys.argv[2]), int(sys.argv[3]), float(sys.argv[4])
    out = []
    with socket.create_connection(("127.0.0.1", port), timeout=10) as sock:
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        for _ in range(count):
            began = time.time()
            sock.sendall(b"x")
            sock.recv(1)
            out.append(round((time.time() - began) * 1000, 3))
            time.sleep(gap)
    print(json.dumps(out))
elif mode == "s3":
    url, count = sys.argv[2], int(sys.argv[3])
    out = []
    for _ in range(count):
        began = time.time()
        with urllib.request.urlopen(url, timeout=10) as reply:
            reply.read()
        out.append(round((time.time() - began) * 1000, 3))
    print(json.dumps(out))
"""


def build():
    if not shutil.which("cargo"):
        tools = Path.home() / "temperd-tools" / "rust"
        os.environ.update(CARGO_HOME=str(tools / "cargo"), RUSTUP_HOME=str(tools / "rustup"),
                          PATH=f"{tools / 'cargo' / 'bin'}:{os.environ['PATH']}")
    os.environ.setdefault("CARGO_TARGET_DIR", "/instance_storage/temperd-real-machines-target")
    built = subprocess.run(["nice", "-n", "10", "cargo", "build", "--release", "--locked", "-j", "8"], cwd=HERE,
                           stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    if built.returncode:
        sys.exit(f"the bank did not build:\n{built.stderr}")
    return Path(os.environ["CARGO_TARGET_DIR"]) / "release" / "bank-actor"


def put_file(machines, host, text, name):
    blob = base64.b64encode(text.encode()).decode()
    machines.run(host, f"mkdir -p {ROOT}/bin && printf %s '{blob}' | base64 -d > {ROOT}/bin/{name}")


def prepare(machines, exe):
    """Puts the binary built here on every machine, checks its hash, and checks it starts there."""
    digest = sha256(exe)
    for host in machines.hosts:
        put_file(machines, host, LAUNCH_SH, "launch.sh")
        put_file(machines, host, RTT_PY, "rtt.py")
        target = f"{machines.home[host]}/temperd-real-machines/bin/bank-actor-{digest[:12]}"
        have = machines.run(host, f"sha256sum '{target}' 2>/dev/null | cut -d' ' -f1 || true").strip()
        if have != digest:
            began = time.time()
            if host == HUB:
                shutil.copyfile(exe, target)
            else:
                copied = subprocess.run(["scp", "-q", *SSH_OPTIONS, str(exe), f"{SPOKES[host]}:{target}"], env=SSH_ENV,
                                        capture_output=True, text=True, timeout=600)
                if copied.returncode:
                    sys.exit(f"scp to {host} failed: {copied.stderr}")
            have = machines.run(host, f"chmod +x '{target}' && sha256sum '{target}' | cut -d' ' -f1", timeout=120).strip()
            if have != digest:
                sys.exit(f"the copy on {host} has the hash {have}, and not {digest}")
            say(f"       copied the binary to {host} in {time.time() - began:.1f} s")
        marker = f"{ROOT}/bin/started-{digest[:12]}"
        if machines.run(host, f"test -e {marker} && echo seen || true").strip():
            continue
        check = f"{machines.home[host]}/temperd-real-machines/check-{os.getpid()}"
        machines.run(host, f"mkdir -p '{check}' && '{target}' certs --dir '{check}/tls' --nodes 1 && test -s '{check}/tls/node-1.pem'")
        started = machines.run(host, (
            f"cd '{check}' && (ulimit -Sn 524288; AWS_ACCESS_KEY_ID=t AWS_SECRET_ACCESS_KEY=t AWS_REGION=us-east-1 "
            f"AWS_EC2_METADATA_DISABLED=true '{target}' node --node 1 --root '{check}/root' --bucket none "
            f"--s3-endpoint http://127.0.0.1:9 --tls-dir '{check}/tls' > '{check}/out' 2>&1 & echo $! > '{check}/pid'; "
            f"sleep 2; p=$(cat '{check}/pid'); kill -9 $p; wait $p 2>/dev/null; true); grep -m1 READY '{check}/out'; rm -rf '{check}'"))
        machines.run(host, f"touch {marker}")
        say(f"       {host}: sha256 {digest[:12]} matches, and it starts: {started.strip()}")


# ---- Probes of one direction between two nodes ----


class Probes:
    """Reads an account homed on Y through node X, for every X and Y, so that each answer crossed X>Y. These add 25 reads a
    second to the load. Each is (began, ended, via, home, how it ended)."""

    GAP_S = 0.2

    def __init__(self, started, out):
        self.started, self.out = started, out
        self.halt = threading.Event()
        self.records = []
        self.lock = threading.Lock()
        self.threads = []

    def start(self):
        for via in run_e2e.FIRST_NODES:
            for home in run_e2e.FIRST_NODES:
                if via != home:
                    account = run_e2e.FIRST_NODES.index(home)
                    thread = threading.Thread(target=self.loop, args=(via, home, account), daemon=True)
                    thread.start()
                    self.threads.append(thread)

    def loop(self, via, home, account):
        port = seat(via)[2]
        sock, reader, tag = None, None, 0
        while not self.halt.is_set():
            tag += 1
            began = time.time()
            try:
                if sock is None:
                    sock = socket.create_connection(("127.0.0.1", port), timeout=2)
                    sock.settimeout(3)
                    reader = sock.makefile("r")
                sock.sendall(f"CALL {tag} 500 {run_e2e.actor_of(account)} balance\n".encode())
                line = reader.readline()
                # No end to the line means a node killed during its answer, as `run_e2e.Client.once` says.
                if not line.endswith("\n"):
                    raise ConnectionError("closed")
                how = line.split(" ")[2].strip()
            except OSError:
                how = "LOST"
                if sock:
                    sock.close()
                sock = None
            with self.lock:
                self.records.append((began, time.time(), via, home, how))
            self.halt.wait(self.GAP_S)
        if sock:
            sock.close()

    def stop(self):
        self.halt.set()
        for thread in self.threads:
            thread.join(timeout=6)
        self.threads = []
        (self.out / "link_probes.json").write_text(json.dumps(self.records))


# ---- A fault during the load ----


class Fault(threading.Thread):
    """`cut:2-3:8` kills both directions' ssh between nodes 2 and 3 and restores them 8 s later. `cut:2>1:8` kills one
    direction's. `stall:2-3:25` stops them with SIGSTOP and resumes them 25 s later. `stall:s3@2:12` stops worker-02's way to the
    bucket. A direction across the hub is cut at its first ssh."""

    def __init__(self, spec, started, out, after_transfers):
        super().__init__(daemon=True)
        self.kind, links, seconds = spec.split(":")
        self.seconds = float(seconds)
        if "-" in links:
            x, y = links.split("-")
            self.links = [f"{x}>{y}", f"{y}>{x}"]
        else:
            self.links = [links]
        self.spec = spec
        self.started, self.out, self.after_transfers = started, out, after_transfers
        self.notes = {"spec": spec}
        self.failure = None

    def run(self):
        try:
            self.wait_for_load()
            tunnels = [self.started.tunnels[name] for name in self.links]
            for tunnel in tunnels:
                self.notes.setdefault("pids", {})[tunnel.name] = tunnel.proc.pid
            self.notes["began"] = time.time()
            for tunnel in tunnels:
                if self.kind == "cut":
                    tunnel.stop()
                else:
                    tunnel.proc.send_signal(signal.SIGSTOP)
            say(f"       FAULT {self.spec}: {self.kind} {self.links} for {self.seconds:.0f} s, "
                f"at {self.count_transfers()} transfers")
            time.sleep(self.seconds)
            for tunnel in tunnels:
                if self.kind == "cut":
                    self.restore(tunnel)
                else:
                    tunnel.proc.send_signal(signal.SIGCONT)
            self.notes["ended"] = time.time()
            time.sleep(2)
            alive = {t.name: t.proc.poll() is None for t in tunnels}
            self.notes["ssh_alive_2s_later"] = alive
            say(f"       FAULT {self.spec}: ended, {self.notes['ended'] - self.notes['began']:.1f} s after it began; ssh alive 2 s later: {alive}")
            for tunnel in tunnels:
                if tunnel.proc.poll() is not None:
                    self.restore(tunnel)
                    self.notes.setdefault("restored_after_it_died", []).append(tunnel.name)
        except Exception as error:  # noqa: BLE001  A failure here must end up in the output.
            self.failure = repr(error)
            say(f"       FAULT {self.spec}: FAILED: {error!r}")

    def restore(self, tunnel):
        deadline = time.time() + 45
        while True:
            tunnel.start()
            try:
                self.started.wait_for_tunnel(tunnel, limit_s=15)
                return
            except RuntimeError:
                # sshd can hold the port for a moment after the old connection dies.
                tunnel.stop()
                if time.time() > deadline:
                    raise
                time.sleep(0.5)

    def count_transfers(self):
        return sum(1 for _, kind, _ in LOG_EVENTS(self.out) if kind == "transfer")

    def wait_for_load(self):
        while self.count_transfers() < self.after_transfers:
            time.sleep(0.25)

    def direct_links(self):
        return [tuple(int(n) for n in link.split(">")) for link in self.links if ">" in link]


# ---- What the logs and the calls measured ----


def spread(values):
    values = sorted(values)
    if not values:
        return {"n": 0}
    pick = lambda p: values[min(len(values) - 1, int(len(values) * p))]
    return {"n": len(values), "p50": round(pick(0.5), 1), "p95": round(pick(0.95), 1), "p99": round(pick(0.99), 1), "max": round(values[-1], 1)}


def measure_run(started, out, fault):
    """Time per transfer, the time back after the kill, and the recovery from a fault."""
    found = {}
    timeline = started.timeline
    calls_file = out / "calls.json"
    if not calls_file.exists():
        return found
    saved = json.loads(calls_file.read_text())
    killed_at, calls = saved["killed_at"], saved["calls"]
    workers = [c for c in calls if c[5] == "worker"]
    before = [c for c in workers if c[1] < killed_at]
    if fault and fault.notes.get("began"):
        before = [c for c in before if c[1] < fault.notes["began"]]
    answered = [c for c in before if c[4] == "OK"]
    found["client_call_ms_before_kill"] = spread([(c[1] - c[0]) * 1000 for c in answered])
    by_via = {}
    for c in answered:
        by_via.setdefault(str(c[3]), []).append((c[1] - c[0]) * 1000)
    found["client_call_ms_before_kill_by_node"] = {k: spread(v) for k, v in sorted(by_via.items())}
    found["client_outcomes_before_kill"] = {}
    for c in before:
        found["client_outcomes_before_kill"][c[4]] = found["client_outcomes_before_kill"].get(c[4], 0) + 1
    if answered:
        span = max(c[1] for c in answered) - min(c[0] for c in answered)
        found["answered_per_s_before_kill"] = round(len(answered) / max(span, 0.001), 1)

    # A transfer's debit to its Response, both on the same node's clock, and only where nothing moved.
    debit, credit = {}, {}
    settle_ms, by_pair = [], {}
    events = LOG_EVENTS(out)
    for node, kind, fields in events:
        # A held transfer's credit waits for its timer, on purpose, so it says nothing about the trip.
        if kind == "transfer" and fields["hold"] == "false":
            debit[int(fields["id"])] = (node, int(fields["at"]))
        elif kind == "credit":
            credit[int(fields["id"])] = (node, int(fields["at"]))
    for node, kind, fields in events:
        if kind == "response" and int(fields["id"]) in debit:
            at_node, at = debit[int(fields["id"])]
            if at_node == node and at < killed_at * 1000:
                settle_ms.append(int(fields["at"]) - at)
    found["debit_to_response_ms_before_kill"] = spread(settle_ms)
    for id_, (out_node, at) in debit.items():
        if id_ in credit and at < killed_at * 1000:
            by_pair.setdefault(f"{out_node}>{credit[id_][0]}", []).append(credit[id_][1] - at)
    # On raw clocks. A smallest gap under 0 would mean a credit before its debit: clocks apart by more than the trip.
    found["debit_to_credit_ms_raw_clocks"] = {k: {**spread(v), "min": min(v)} for k, v in sorted(by_pair.items())}

    if timeline.get("restart_label") is not None:
        label = timeline["restart_label"]
        kill_ms = timeline["kill_on_its_machine_ms"]
        first_ev = {}
        for node, kind, fields in events:
            if node == label and "at" in fields and kind in ("transfer", "credit", "load", "fired", "response"):
                first_ev.setdefault(kind, int(fields["at"]))
        found["restart"] = {
            "after_s_began": round(timeline["restart_began_driver"] - timeline["kill_driver"], 2),
            "ready_s": round(timeline["restart_ready_driver"] - timeline["kill_driver"], 2),
            "lease_s": round(timeline.get("restart_lease_driver", 0) - timeline["kill_driver"], 2),
            # Both ends on the restarted node's own machine and clock.
            "first_on_it_s": {k: round((v - kill_ms) / 1000, 2) for k, v in sorted(first_ev.items())},
            "accounts_loaded_on_it": sum(1 for node, kind, _ in events if node == label and kind == "load"),
            "loads_on_others_after_kill": sum(1 for node, kind, fields in events if kind == "load" and node not in (label, timeline["victim"])
                                              and node in run_e2e.FIRST_NODES and int(fields["at"]) > kill_ms),
        }
        through = [c for c in workers if c[3] == label and c[4] == "OK"]
        if through:
            found["restart"]["first_worker_call_through_it_s"] = round(min(c[1] for c in through) - killed_at, 2)

    probes_file = out / "link_probes.json"
    if probes_file.exists():
        probes = json.loads(probes_file.read_text())
        found["links"] = {}
        for via in run_e2e.FIRST_NODES:
            for home in run_e2e.FIRST_NODES:
                mine = sorted(p for p in probes if p[2] == via and p[3] == home)
                if mine:
                    found["links"][f"{via}>{home}"] = {"sent": len(mine), "answered": sum(1 for p in mine if p[4] == "OK")}
        victim = timeline.get("victim")
        if victim is not None:
            back = {}
            for via in run_e2e.FIRST_NODES:
                if via != victim:
                    answered = [p[1] for p in probes if p[2] == via and p[3] == victim and p[4] == "OK" and p[0] > killed_at]
                    if answered:
                        back[f"{via}>{victim}"] = round(min(answered) - killed_at, 2)
            found["kill_to_probe_answered_s"] = back
        if fault and fault.notes.get("ended"):
            found["fault"] = fault_recovery(probes, fault, killed_at)
    return found


def fault_recovery(probes, fault, killed_at):
    """For each direction the fault touched: what its probes heard during the fault, and when one was answered after it."""
    began, ended = fault.notes["began"], fault.notes["ended"]
    links = {}
    for via, home in fault.direct_links():
        mine = sorted((p for p in probes if p[2] == via and p[3] == home), key=lambda p: p[1])
        during = [p for p in mine if began <= p[1] <= ended]
        last_ok = max((p[1] for p in mine if p[4] == "OK" and p[1] <= ended and p[1] >= began), default=None)
        first_after = next((p for p in mine if p[1] > ended and p[4] == "OK"), None)
        outcomes = {}
        for p in during:
            outcomes[p[4]] = outcomes.get(p[4], 0) + 1
        slowest_after = max((p[1] - p[0] for p in mine if ended < p[1] < ended + 30), default=0)
        links[f"{via}>{home}"] = {
            "during": outcomes,
            "answered_into_fault_s": round(last_ok - began, 2) if last_ok else None,
            "answered_after_fault_ended_s": round(first_after[1] - ended, 2) if first_after else None,
            "slowest_probe_in_next_30_s_ms": round(slowest_after * 1000),
        }
    return {**{k: v for k, v in fault.notes.items() if k not in ("began", "ended")},
            "began_s_before_kill": round(killed_at - began, 1), "ended_s_before_kill": round(killed_at - ended, 1),
            "lasted_s": round(ended - began, 2), "links": links}


# ---- Showing that nothing remains ----


def recorded():
    if not STATE.exists():
        return []
    return [json.loads(line) for line in STATE.read_text().splitlines() if line.strip()]


def our_ports():
    ports = {S3_PORT, 28102, 28103, 28192, 28193}
    for _, port, client in SEATS.values():
        ports |= {port, client}
    return ports | set(ECHO_PORTS.values())


def still_running(machines):
    """Every recorded process that is still there, other than this script's own shells. A process counts only if its pid and its
    start time both match the record, so that a reused pid is never taken for one of these."""
    left = []
    own = {shell.proc.pid for shell in machines.shells.values()}
    by_host = {}
    for entry in recorded():
        by_host.setdefault(entry["host"], {})[entry["pid"]] = entry
    for host, entries in by_host.items():
        if host not in machines.shells:
            continue
        pids = " ".join(str(p) for p in entries if not (host == HUB and p in own))
        if not pids:
            continue
        out = machines.run(host, "for p in " + pids + "; do if [ -r /proc/$p/stat ]; then "
                                 "printf '%s %s ' $p $(awk '{print $22}' /proc/$p/stat); tr '\\0' ' ' < /proc/$p/cmdline; echo; fi; done")
        for line in out.splitlines():
            words = line.split(" ", 2)
            if len(words) >= 2 and words[0].isdigit() and entries[int(words[0])]["began"] == words[1]:
                left.append((host, int(words[0]), entries[int(words[0])]["what"], (words[2] if len(words) > 2 else "")[:120]))
    return left


def show_clean(machines):
    """Prints what remains: processes, listeners on this script's ports, and the container."""
    left = still_running(machines)
    listeners = {host: sorted(machines.listening(host, our_ports())) for host in machines.hosts}
    container = subprocess.run(["docker", "ps", "-a", "--filter", f"name={CONTAINER}", "--format", "{{.Names}}"],
                               capture_output=True, text=True).stdout.strip()
    say(f"       REMAINING: {len(left)} recorded processes {left}, listeners {listeners}, container {container!r}")
    return not left and not any(listeners.values()) and not container


def cleanup():
    write_ssh_config()
    machines = Machines()
    try:
        for host, pid, what, _ in still_running(machines):
            say(f"       stopping {what}, pid {pid} on {host}")
            machines.run(host, f"kill -CONT {pid} 2>/dev/null; kill -9 {pid} 2>/dev/null || true")
        time.sleep(1)
        subprocess.run(["docker", "rm", "-f", CONTAINER], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return 0 if show_clean(machines) else 1
    finally:
        machines.close()


# ---- Round trips, away from any load ----


def echo_tunnels():
    return [
        ("echo-1>2", "L", "worker-02", 27192, 27192),
        ("echo-1>3", "L", "worker-03", 27193, 27193),
        ("echo-2>3.hub", "L", "worker-03", 28193, 27193),
        ("echo-3>2.hub", "L", "worker-02", 28192, 27192),
        ("echo-2>1", "R", "worker-02", 27194, 27194),
        ("echo-3>1", "R", "worker-03", 27194, 27194),
        ("echo-2>3", "R", "worker-02", 27193, 28193),
        ("echo-3>2", "R", "worker-03", 27192, 28192),
    ]


def start_echoes(started):
    rtt = "temperd-real-machines/bin/rtt.py"
    for host, port in ECHO_PORTS.items():
        started.machines.run(host, f"mkdir -p '{started.home_of_run[host]}'")
        started.launch(host, f"echo-{port}", ["python3", "-I", f"{started.machines.home[host]}/{rtt}", "echo", str(port)])
    deadline = time.time() + 20
    for host, port in ECHO_PORTS.items():
        while not started.machines.listening(host, [port]):
            if time.time() > deadline:
                raise RuntimeError(f"no echo on {host}")
            time.sleep(0.1)


def rtt_from(started, host, port, count, gap):
    path = f"{started.machines.home[host]}/temperd-real-machines/bin/rtt.py"
    out = started.machines.run(host, f"python3 -I '{path}' client {port} {count} {gap}", timeout=count * gap + 60)
    return spread(json.loads(out))


def s3_from(started, host, count):
    path = f"{started.machines.home[host]}/temperd-real-machines/bin/rtt.py"
    out = started.machines.run(host, f"python3 -I '{path}' s3 http://127.0.0.1:{S3_PORT}/_localstack/health {count}", timeout=120)
    return spread(json.loads(out))


def measure(args, machines, exe, out):
    """Round trips with no load running, and the clocks over a few minutes."""
    started = OnMachines(args, machines, out)
    results = {}
    try:
        started.prepare_hosts(exe, make_certs(exe, started))
        started.container_up()
        started.open_tunnels()
        start_echoes(started)
        count, gap = 2000, 0.005
        pairs = [("1>2 (this machine to worker-02)", HUB, 27192), ("1>3", HUB, 27193), ("2>1", "worker-02", 27194), ("3>1", "worker-03", 27194),
                 ("2>3 (across the hub)", "worker-02", 27193), ("3>2 (across the hub)", "worker-03", 27192)]
        results["tcp_echo_ms"] = {name: rtt_from(started, host, port, count, gap) for name, host, port in pairs}
        results["loopback_echo_ms"] = {host: rtt_from(started, host, ECHO_PORTS[host], 2000, gap) for host in machines.hosts if host == HUB}
        results["s3_health_get_ms_new_connection_each"] = {host: s3_from(started, host, 200) for host in machines.hosts}
        results["clocks"] = []
        for _ in range(args.clock_samples):
            results["clocks"].append({"at": time.time(), **machines.clocks()})
            time.sleep(args.clock_gap_s)
    finally:
        started.remove()
    (out / "measures.json").write_text(json.dumps(results, indent=1))
    say(json.dumps(results, indent=1))


def make_certs(exe, started):
    tls = started.scratch / "tls"
    subprocess.run([str(exe), "certs", "--dir", str(tls), "--nodes", ",".join(map(str, run_e2e.FIRST_NODES + run_e2e.NEW_NODES))], check=True)
    return tls


# ---- A run ----


# What `run_e2e.py` reads its verdicts from, without waiting. For the threads that only poll.
LOG_EVENTS = run_e2e.events


def caught_up_events(started):
    def events(out):
        started.catch_up()
        return LOG_EVENTS(out)

    return events


def run_once(args, machines, exe, out):
    run_e2e.VICTIM = args.victim
    if args.kill_at:
        run_e2e.KILL_AT = args.kill_at
        run_e2e.QUIET_TIMERS_AT = args.kill_at - 0.15
    run_e2e.random.seed(args.seed)
    began = time.time()
    verdicts = None
    started = OnMachines(args, machines, out)
    run_e2e.events = caught_up_events(started)
    fault = None
    clocks = {"before": machines.clocks()}
    say(f"       clocks before, against this machine: {clocks['before']}")
    try:
        started.prepare_hosts(exe, make_certs(exe, started))
        started.container_up()
        started.open_tunnels()
        if args.echo:
            start_echoes(started)
        started.probes = Probes(started, out)
        watcher = threading.Thread(target=start_probes_when_loaded, args=(started, out), daemon=True)
        watcher.start()
        if args.fault:
            fault = Fault(args.fault, started, out, args.fault_after_transfers)
            fault.start()
        rtt_threads = under_load_rtts(args, started)
        verdicts = run_e2e.run(args, started, str(exe), out)
        for thread in rtt_threads:
            thread.join(timeout=120)
        if fault:
            fault.join(timeout=5)
    finally:
        try:
            clocks["after"] = machines.clocks()
            say(f"       clocks after, against this machine: {clocks['after']}")
        finally:
            started.remove()
    lines = compare_logs(started, out)
    measures = measure_run(started, out, fault)
    measures["clocks"] = clocks
    measures["log_lines_checked"] = lines
    measures["panics"] = panics(out)
    measures["timeline"] = started.timeline
    measures["rtt_under_load"] = getattr(started, "rtt_under_load", {})
    if fault:
        measures.setdefault("fault", {"failure": fault.failure, **fault.notes})
    (out / "measures.json").write_text(json.dumps(measures, indent=1))
    say("MEASURES " + json.dumps({k: v for k, v in measures.items() if k not in ("clocks", "timeline")}))
    passed = verdicts.all_passed()
    failed = [name for name, ok in verdicts.lines if not ok]
    say(f"Removed {CONTAINER}, the tunnels, the nodes and their disks. Whole run {time.time() - began:.1f} s.")
    if args.sabotage != "none":
        say(f"VERDICT: {'PASS, so this sabotage went unnoticed' if passed else 'FAIL, as a sabotaged run should'} "
            f"(sabotage {args.sabotage}; red: {failed})")
    else:
        say(f"VERDICT: {'PASS' if passed else 'FAIL'}" + (f" (red: {failed})" if failed else ""))
    return 0 if passed else 1


def start_probes_when_loaded(started, out):
    """The probes read accounts the load's opening has made, so they wait for its first transfer."""
    deadline = time.time() + 180
    while time.time() < deadline:
        if any(kind == "transfer" for _, kind, _ in LOG_EVENTS(out)):
            started.probes.start()
            return
        time.sleep(0.2)


def under_load_rtts(args, started):
    """With `--echo`, round trips on the tunnels' routes while the load runs."""
    if not args.echo:
        return []
    started.rtt_under_load = {}

    def one(name, host, port):
        while not started.probes.threads:
            time.sleep(0.1)
        path = f"{started.machines.home[host]}/temperd-real-machines/bin/rtt.py"
        directory = started.home_of_run[host]
        file = f"rtt-{name.replace('>', '-to-')}"
        # Its own process on that machine, so that the machine's one shell stays free for a kill.
        started.launch(host, file, ["python3", "-I", path, "client", str(port), "4000", "0.005"])
        status = started.wait_long(host, f"{directory}/{file}.status", 120)
        out = started.machines.run(host, f"cat '{directory}/{file}.log'")
        if status == 0:
            started.rtt_under_load[name] = spread(json.loads(out))

    threads = []
    for name, host, port in [("1>2", HUB, 27192), ("2>1", "worker-02", 27194), ("2>3", "worker-02", 27193), ("3>2", "worker-03", 27192)]:
        threads.append(threading.Thread(target=one, args=(name, host, port), daemon=True))
        threads[-1].start()
    return threads


def wait_long(self, host, path, limit_s):
    deadline = time.time() + limit_s
    while time.time() < deadline:
        said = self.machines.run(host, f"cat '{path}' 2>/dev/null || true").strip()
        if said:
            return int(said)
        time.sleep(0.5)
    raise RuntimeError(f"{path} on {host} did not appear")


OnMachines.wait_long = wait_long


def compare_logs(started, out):
    """Each machine's own log against this machine's copy: the same number of lines."""
    counts = {}
    for host in started.machines.hosts:
        said = started.machines.run(host, f"cd '{started.home_of_run[host]}' && wc -l node-*.log 2>/dev/null | grep -v total || true")
        for line in said.splitlines():
            lines, name = line.split()
            copy = out / name
            mine = sum(1 for _ in open(copy, "rb")) if copy.exists() else None
            counts[name] = {"on_its_machine": int(lines), "copy": mine, "host": host}
    return counts


def panics(out):
    found = {}
    for path in sorted(out.glob("node-*.log")):
        for line in path.read_text(errors="replace").splitlines():
            if "panicked" in line or "RUST_BACKTRACE" in line:
                found.setdefault(path.name, []).append(line[:300])
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--name", help="this run's name, for its folders")
    parser.add_argument("--out", help="where this machine keeps the logs. By default the inputs folder's runs/<name>")
    parser.add_argument("--sabotage", default="none", choices=["none", "double-credit", "no-timer", "wipe-bucket"])
    parser.add_argument("--accounts", type=int, default=100)
    parser.add_argument("--transfers", type=int, default=1000)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--victim", type=int, default=2, choices=run_e2e.FIRST_NODES)
    parser.add_argument("--call-timeout-ms", type=int, default=run_e2e.CALL_TIMEOUT_MS)
    parser.add_argument("--restart-after-s", type=float, default=3.0, help="how long after the kill the node comes back. Below 0, never")
    parser.add_argument("--kill-at", type=float, help="how far through the load the kill comes, by default run_e2e.py's")
    parser.add_argument("--fault", help="see Fault")
    parser.add_argument("--fault-after-transfers", type=int, default=300)
    parser.add_argument("--echo", action="store_true", help="also measure round trips under the load")
    parser.add_argument("--one-machine", action="store_true", help="the same driver with every node on this machine, and no tunnels")
    parser.add_argument("--measure", action="store_true", help="only the round trips and clocks, with no nodes")
    parser.add_argument("--clock-samples", type=int, default=5)
    parser.add_argument("--clock-gap-s", type=float, default=30)
    parser.add_argument("--prepare", action="store_true", help="only copy the binary and check it starts on each machine")
    parser.add_argument("--cleanup", action="store_true", help="stop whatever a crashed run left, and show that nothing remains")
    args = parser.parse_args()
    if args.cleanup:
        return cleanup()
    exe = build()
    args.echo = args.echo or args.measure
    if args.one_machine and args.echo:
        parser.error("--echo and --measure need the other machines")
    write_ssh_config()
    machines = Machines(one_machine=args.one_machine)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("terminated"))
    code = 1
    try:
        machines.disks()
        taken = machines_taking_our_ports(machines)
        if taken:
            sys.exit(f"these ports are taken, so something else is here: {taken}")
        prepare(machines, exe)
        if args.prepare:
            return 0
        if not args.name:
            parser.error("--name is required")
        out = Path(args.out) if args.out else INPUTS / "runs" / args.name
        if out.exists() and any(out.iterdir()):
            sys.exit(f"{out} is not empty: a run's logs are not overwritten")
        out.mkdir(parents=True, exist_ok=True)
        say(f"bank-actor across {len(machines.hosts)} machines, sabotage {args.sabotage}, {args.accounts} accounts, {args.transfers} "
            f"transfers, seed {args.seed}, victim {args.victim}, restart after {args.restart_after_s} s, call timeout "
            f"{args.call_timeout_ms} ms, fault {args.fault}, one machine {args.one_machine}. Binary {sha256(exe)[:12]}. Logs: {out}")
        code = measure(args, machines, exe, out) or 0 if args.measure else run_once(args, machines, exe, out)
    finally:
        clean = show_clean(machines)
        machines.close()
        say(f"       CLEAN: {clean}")
    return code


def machines_taking_our_ports(machines):
    return {host: sorted(found) for host in machines.hosts if (found := machines.listening(host, our_ports()))}


if __name__ == "__main__":
    # `os._exit`, because a load's worker that can't finish must not keep this process alive once everything is cleaned up.
    try:
        status = main()
    except SystemExit as stop:
        if isinstance(stop.code, str):
            print(stop.code, flush=True)
        status = stop.code if isinstance(stop.code, int) else 1
    sys.stdout.flush()
    os._exit(status or 0)
