"""The judge the on-host log and timers models share. They are not on the `small` crate: each property is named
"<id> <name>", and each model has its own shortest-run search, `--mode=shortest --stop=<id>`. A full search finds which
properties fail, here on four threads, so the run it prints is an upper bound; each that fails is then searched again with
that shortest-run search, at most MAX_SHORTEST per plant, and its length is a shortest one. A property a model pins as failing
(the log model's X-1, finding F-L1) is reported apart: a plant is caught only by some other property.

plants.py hands a judge only the run's output, so this wraps the harness's `run` to see the binary and the arguments, and
appends each shortest search's output to the plant's own output file (the newest in the model's output folder).
"""
import re
import __main__ as H

MAX_SHORTEST = 3
SEEN = {}
_run = H.run


def _seeing(binary, args, cwd):
    SEEN.update(binary=binary, args=args, cwd=cwd)
    return _run(binary, args, cwd)


H.run = _seeing


def make_judge(model, pinned=()):
    out_dir = H.STATE / "out" / model.replace("/", "-")

    def keep(text):
        files = [f for f in out_dir.glob("*.txt") if f.name != "summary.txt"]
        if files:
            with open(max(files, key=lambda f: f.stat().st_mtime), "a") as f:
                f.write(text)

    def judge(code, stdout, stderr):
        if "--mode=shortest" in SEEN["args"]:
            # A plant whose state space has no end is searched only for its shortest run to one property.
            m = re.search(r"^(\S+) FAILS: shortest run, (\d+) steps; (\d+) states", stdout, re.M)
            if m:
                return f"{m[1]} ({m[2]}, a shortest-run search only; {m[3]} states)"
            m = re.search(r"^(\S+): not found in (\d+) states", stdout, re.M)
            if m:
                return f"NOT CAUGHT: {m[1]} not found in {m[2]} states (a shortest-run search only)"
            return f"no result: exit {code} {stderr.strip()[-300:]}"
        head = re.search(r"^states: (\d+) unique.*?(exhaustive|STOPPED.*)$", stdout, re.M)
        if code != 0 or not head:
            why = "memory cap or crash" if code in (-6, -9, 134, 137) else "timeout" if code == 124 else "error"
            return f"no result: exit {code} ({why}) {stderr.strip()[-300:]}"
        if "STOPPED" in head[2]:
            return f"no result: the search stopped ({head[1]} states)"
        lines, failed = stdout.splitlines(), []
        for i, line in enumerate(lines):
            m = re.match(r"^  (\S+) \S+\s+FAILS", line)
            if m:
                steps = 0
                for nxt in lines[i + 1:]:
                    if re.match(r"^\s+\d+\. ", nxt):
                        steps += 1
                    else:
                        break
                failed.append((m[1], steps))
        unreached = re.findall(r"^  (\S+) \S+\s+NOT REACHED$", stdout, re.M)
        base = " ".join(w for w in SEEN["args"].split() if not w.startswith(("--mode", "--threads", "--time")))
        words, searched = [], 0
        for pid, upper in failed:
            if pid in pinned:
                continue
            if searched < MAX_SHORTEST:
                searched += 1
                args = f"{base} --mode=shortest --stop={pid}"
                c, out, _ = _run(SEEN["binary"], args, SEEN["cwd"])
                keep(f"\n=== {args}\nexit {c}\n{out}\n")
                found = re.search(rf"^{re.escape(pid)} FAILS: shortest run, (\d+) steps", out, re.M)
                words.append(f"{pid} ({found[1]})" if found else f"{pid} (at most {upper}; the shortest search gave no result)")
            else:
                words.append(f"{pid} (at most {upper})")
        text = ", ".join(words) if words else f"NOT CAUGHT ({head[1]} states, every property holds{' but the pinned' if pinned else ''})"
        for pid in pinned:
            text += f"; {pid} {'fails, as pinned' if any(p == pid for p, _ in failed) else 'HOLDS (it is pinned failing)'}"
        if unreached:
            text += f"; witnesses not reached: {', '.join(unreached)}"
        return text

    return judge
