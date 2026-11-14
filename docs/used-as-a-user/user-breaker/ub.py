#!/usr/bin/env python3
"""A user's driver: HTTP over a socket from outside the process, no key or token ever printed."""
import http.client, json, os, re, signal, socket, subprocess, sys, threading, time

REPO = os.path.expanduser("~/wt/user-breaker")
HERE = os.path.dirname(os.path.abspath(__file__))

class Ans:
    def __init__(self, status, body, ms, err=None):
        self.status, self.body, self.ms, self.err = status, body, ms, err
    def json(self):
        try:
            return json.loads(self.body)
        except Exception:
            return None
    def __repr__(self):
        b = self.body[:400] if self.body is not None else b""
        if isinstance(b, bytes):
            b = b.decode("utf8", "replace")
        return f"{self.status if self.status else 'NO-ANSWER:'+str(self.err)} {b} [{self.ms}ms]"

class Run:
    def __init__(self, dir, port=int(os.environ.get("UB_PORT", "21490")), bucket_port=int(os.environ.get("UB_BPORT", "21443")), bucket=os.environ.get("UB_BUCKET", "ubreak2")):
        self.dir, self.port, self.bucket_port, self.bucket = dir, port, bucket_port, bucket
        self.keys = f"{dir}/keys"
        self.statef = f"{dir}/state.json"
        self.state = json.load(open(self.statef)) if os.path.exists(self.statef) else {}
        self.pid = self.state.get("pid")
        self.lock = threading.Lock()

    def save(self):
        self.state["pid"] = self.pid
        json.dump(self.state, open(self.statef, "w"), indent=1)

    def tool(self, *a):
        return subprocess.run(["python3", "-I", f"{REPO}/tools/first-run/token.py", *a], stdout=subprocess.PIPE, check=True).stdout.decode().strip()

    def mint(self, who, pem, iss, aud, sub, *client):
        fd = os.open(f"{self.keys}/{who}.token", os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        os.write(fd, self.tool("sign", f"{self.keys}/{pem}.pem", "k1", iss, aud, sub, *client).encode())
        os.close(fd)

    def fresh_tokens(self):
        op, site, other = "https://operator.ub.invalid/", "https://site.ub.invalid/", "https://other.ub.invalid/"
        self.mint("platform", "operator", op, "platform", "operator")
        self.mint("ann", "site", site, "records", "subject-ann")
        self.mint("cal", "site", site, "records", "subject-cal")
        self.mint("agent", "site", site, "records", "subject-ann", "ub-agent")
        self.mint("bea", "other", other, "records", "subject-bea")

    def bearer(self, who):
        return open(f"{self.keys}/{who}.token").read().strip()

    def call(self, who, method, path, body=None, key=None, headers=None, timeout=90, raw_auth=None):
        h = dict(headers or {})
        if who and who != "none":
            h["Authorization"] = "Bearer " + self.bearer(who)
        if raw_auth is not None:
            h["Authorization"] = raw_auth
        if key is not None:
            h["Idempotency-Key"] = key
        if isinstance(body, (dict, list)):
            body = json.dumps(body).encode()
        elif isinstance(body, str):
            body = body.encode()
        t = time.time()
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=timeout)
        try:
            c.request(method, path, body=body, headers=h)
            r = c.getresponse()
            b = r.read()
            return Ans(r.status, b, int((time.time() - t) * 1000))
        except Exception as e:
            return Ans(None, b"", int((time.time() - t) * 1000), err=type(e).__name__ + ":" + str(e)[:80])
        finally:
            c.close()

    # ---- the node
    def serving(self):
        args = []
        for a in self.state.get("apps", []):
            args += ["--app", a["prefix"], a["hash"], a["store"]]
        return args

    def start_node(self, serving=True, ulimit=None, data=None, port=None, log=None, extra=()):
        # As a supervisor would: a start that stops on its own is tried again, and says so.
        for i in range(30):
            ms = self.start_once(serving, ulimit, data, port, log, extra)
            if ms is not None:
                return ms
            print(f"(the node's start stopped, try {i}: {self.log_tail(1, log=log)[-1][:150]})", flush=True)
            time.sleep(1)
        return None

    def messaging(self):
        """A node's Messaging port, which the system picks, and its certificate, made once for the run as run.sh makes it."""
        if not os.path.exists(f"{self.keys}/node.pem"):
            subprocess.run([f"{REPO}/tools/first-run/node-keys.sh", self.keys], check=True)
        return ["--messaging", ":0", "--node-authority", f"{self.keys}/node-authority.pem",
                "--node-certificate", f"{self.keys}/node.pem", "--node-key", f"{self.keys}/node-key.pem"]

    def start_once(self, serving=True, ulimit=None, data=None, port=None, log=None, extra=()):
        args = [f"{REPO}/target/debug/temper-serve", "--listen", f":{port or self.port}", "--bucket-endpoint", f"http://127.0.0.1:{self.bucket_port}",
                "--bucket", self.bucket, "--bucket-keys", f"{self.dir}/secrets/keys", "--node", str(getattr(self, "node", 1)), "--data", data or f"{self.dir}/data",
                "--root-key", f"{self.keys}/root", "--platform-issuer", f"{self.keys}/operator-issuer"] + self.messaging()
        if serving:
            args += self.serving()
        args += list(extra)
        log = log or f"{self.dir}/out/node.log"
        before = self.lives(log)
        lim = ulimit if ulimit else "$(ulimit -Hn)"
        out = open(log, "ab")
        p = subprocess.Popen(["bash", "-c", f'ulimit -n {lim}; exec "$@"', "--"] + args, stdout=out, stderr=out, start_new_session=True)
        self.pid = p.pid
        self.proc = p
        self.save()
        t = time.time()
        while time.time() - t < 280:
            if self.lives(log) > before:
                return int((time.time() - t) * 1000)
            if p.poll() is not None:
                return None
            time.sleep(0.1)
        return None

    def lives(self, log=None):
        try:
            return open(log or f"{self.dir}/out/node.log", errors="replace").read().count("listening on")
        except FileNotFoundError:
            return 0

    def kill9(self):
        if self.pid:
            try:
                os.kill(self.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            self.reap()

    def reap(self):
        try:
            self.proc.wait(timeout=20)
        except Exception:
            pass

    def alive(self):
        if hasattr(self, "proc"):
            return self.proc.poll() is None
        try:
            os.kill(self.pid, 0)
            return True
        except Exception:
            return False

    def log_tail(self, n=15, grep=None, log=None):
        lines = open(log or f"{self.dir}/out/node.log", errors="replace").read().splitlines()
        if grep:
            lines = [l for l in lines if grep in l]
        return lines[-n:]

    def docker(self, *a):
        return subprocess.run(["docker", *a], stdout=subprocess.PIPE, stderr=subprocess.STDOUT).stdout.decode()

    def path(self, app, rec, id):
        return f"/apps/{self.state['ids'][app]}/tdata/{rec}('{id}')"

def run_from_env():
    return Run(os.environ.get("UB_RUN", os.path.expanduser("~/ub2/run")))
