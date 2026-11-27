#!/usr/bin/env -S python3 -I
# quint-held's own runner: the log and timers models in this folder under TLC, as checks/85-quint-models-on-tlc runs the ones in
# ../quint, from a copy of that check with this folder's paths. Each runs as results.txt beside this says: each model at its
# default size to a complete pass with every property, each rule README.md names taken out and caught by the property
# RESULTS.md names, each witness reached. What TLC finds and how far must be what results.txt says. Larger sizes are in
# larger.txt, run with `--larger`; `--rows FILE` runs any file of rows in the same form. Run it on a workspace, from anywhere.
#
# TLC reads the compiled TLA+ modules under tla/, not the Quint text: Quint 0.33's `quint compile --target tlaplus` runs Apalache
# 0.62.1, which few machines have. tla/compiled.txt names the sha256 of each Quint file here and each module, so a Quint file
# changed with no compile after it fails. Where the pinned Quint and that Apalache are both on the machine, each model is compiled
# again, offline in a network namespace with a loopback of its own, and must come out as what is checked in; where they aren't,
# every row runs and then this exits 2, as the compile tested nothing (QUINT_HELD_COMPILE=0, and --larger, leave the compile
# to the run that does it: 85's run of results.txt, which exits 2 itself with no compiler). `--compile` writes
# the modules and compiled.txt from the text, where the compiler runs.
#
# None of the checks runs this yet (README.md, "In the checks"): it keeps no pass, and runs every row each time.
#
# A rule taken out that's caught by another property, or no longer caught, a property that stops holding and a witness no longer
# reached exit 1, and so do a count that moved with every result in place, a stale compile, a compile that differs and a
# rows file naming a model or count that isn't there: each is what this tested coming out other than the tree says. Exit 2
# is only for what could not run here, so tested nothing: no tlc, a TLC that isn't the pinned one, no pinned compiler, a
# compile that failed or stopped (a box can break one), a run that stopped. Findings come first.

import concurrent.futures
import hashlib
import json
import os
import re
import resource
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
from pathlib import Path

NAME = "quint-held/check.py"
QUINT_DIR = Path(__file__).resolve().parent
COMPILED_DIR = QUINT_DIR / "tla"
COMPILED = COMPILED_DIR / "compiled.txt"
RESULTS = QUINT_DIR / "results.txt"
LARGER = QUINT_DIR / "larger.txt"
# The TLC these were measured with, by the first line it prints: tla2tools.jar in ~/opt/tlaplus-1.8.0 on the workspaces.
TLC_VERSION = "TLC2 Version 2026.10.26.231022 (rev: fad899c)"
# The Quint and Apalache the modules were compiled with. Another version may print another module, so it compiles nothing here.
QUINT_VERSION = "0.33.0"
APALACHE_VERSION = "0.62.1"
LIMIT_SECONDS = 1200
# Runs at once, TLC's workers for a complete search, and TLC's heap, for each file of rows. TLC's own default heap is a quarter of
# the machine's memory. The plant round ran TLC at 4 GB, and so do these; QUINT_HELD_AT_ONCE sets the runs at once.
AT_ONCE = int(os.environ.get("QUINT_HELD_AT_ONCE", "4"))
HEAP = os.environ.get("TLC_HEAP", "-Xmx4g")

# Each model's settings, as run.sh has them: whether a state with no step is an error, its constants at the default size, and
# the invariants a run checks unless its row names one.
MODELS = {
    "log": (
        False,
        ['NODE_NAMES={"n1","n2"}', "CRASHES=1", "STEALS=1", 'KEYS={"k1","k2"}', 'MOVES={"a","b"}'],
        "one_holder_per_actor_and_epoch an_answered_commit_survives_every_later_restore"
        " a_replaced_holders_unanswered_write_never_becomes_visible one_commit_per_key a_repeat_gets_its_first_receipt",
    ),
    "timers": (
        True,
        ['NODE_NAMES={"n1","n2"}', "CRASHES=1", "STEALS=1", "TIME_LIMIT=2", "FIRE_RETRIES=1", "ARM_THIRD=FALSE"],
        "a_fire_applies_once a_cancelled_or_replaced_timer_never_fires a_replace_leaves_one_timer_live"
        " no_fire_before_its_due_time a_give_up_is_recorded_after_every_retry"
        " no_delivery_before_its_due_time no_unloaded_actor_sleeps_past_a_due_timer",
    ),
}
# The Quint files each module is compiled from, and the modules it extends that TLC doesn't ship.
SOURCES = {"log": ["kernel.qnt", "log.qnt"], "timers": ["kernel.qnt", "timers.qnt"]}
EXTENDED = ["Apalache.tla", "Variants.tla"]
# Brings up the loopback in a network namespace with nothing else in it, then runs the command: the compiler's Apalache server
# listens on a fixed port, so each compile gets its own, and nothing can be fetched.
LOOPBACK_UP = (
    "import fcntl, os, socket, struct, sys\n"
    "s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)\n"
    "flags = struct.unpack('16sh', fcntl.ioctl(s, 0x8913, struct.pack('16sh', b'lo', 0)))[1]\n"
    "fcntl.ioctl(s, 0x8914, struct.pack('16sh', b'lo', flags | 1))\n"
    "os.execvp(sys.argv[1], sys.argv[1:])\n"
)


class NoResult(Exception):
    """A run that says nothing: it stopped, or TLC isn't the one pinned, or its output names no result."""


def stop(code, words):
    print(f"{NAME}: {words}", file=sys.stderr, flush=True)
    sys.exit(code)


def say(words):
    print(f"{NAME}: {words}", flush=True)


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def module_text(output):
    """The compiled module: what the compiler prints from its MODULE line on. Before it may come the Apalache server's log."""
    found = re.search(r"^-{4,} *MODULE ", output, re.M)
    return output[found.start():] if found else None


def compiler():
    """The pinned Quint and the jar of the Apalache it runs, if this machine has both, or else why not."""
    quint = shutil.which("quint")
    if not quint:
        return None, "there is no quint on PATH"
    package = Path(os.path.realpath(quint)).parent.parent.parent / "package.json"
    try:
        version = json.loads(package.read_text())["version"]
    except (OSError, ValueError, KeyError):
        return None, f"Quint's version can't be read from {package}"
    if version != QUINT_VERSION:
        return None, f"Quint is {version}, not {QUINT_VERSION}, which the modules were compiled with"
    home = Path(os.environ.get("QUINT_HOME") or Path.home() / ".quint")
    jar = home / f"apalache-dist-{APALACHE_VERSION}" / "apalache" / "lib" / "apalache.jar"
    if not jar.is_file():
        return None, f"there is no Apalache {APALACHE_VERSION} under {home}, and Quint would fetch it from GitHub"
    if not shutil.which("unshare") or subprocess.run(["unshare", "-rn", "true"], capture_output=True).returncode != 0:
        return None, "no network namespace can be made here to compile in"
    return (quint, jar, version), ""


def compile_model(quint, model, scratch):
    """One model compiled offline, in a folder and a network namespace of its own."""
    work = tempfile.mkdtemp(dir=scratch)
    source = (QUINT_DIR / f"{model}.qnt").resolve()
    # Apalache's server writes its log into the folder it starts in, and a folder of its own into the temporary directory.
    try:
        out = subprocess.run(
            ["unshare", "-rn", sys.executable, "-I", "-c", LOOPBACK_UP, quint, "compile", "--target", "tlaplus", str(source)],
            cwd=work, capture_output=True, text=True, timeout=LIMIT_SECONDS, env=dict(os.environ, TMPDIR=work),
        )
    except subprocess.TimeoutExpired:
        raise NoResult(f"compiling {model} stopped at {LIMIT_SECONDS} s") from None
    text = module_text(out.stdout)
    # A compile that fails can't be told from a box that broke it (an Apalache killed for memory, a namespace refused, no
    # java), so it is no result, exit 2, as a stopped one is; raised, not stopped, so the findings come first.
    if out.returncode != 0 or text is None:
        raise NoResult(f"{model} did not compile here (exit {out.returncode}): {out.stderr[-2000:]}")
    return text


def extended_module(jar, name):
    with zipfile.ZipFile(jar) as archive:
        return archive.read(f"tla2sany/StandardModules/{name}").decode()


def pinned_hashes():
    rows = [line for line in COMPILED.read_text().splitlines() if line.strip() and not line.startswith("#")]
    return dict((field.strip() for field in row.split("|")) for row in rows)


def check_hashes():
    """Each Quint file is the text its module was compiled from, and each module is what was compiled."""
    pinned = pinned_hashes()
    files = sorted(path.name for path in QUINT_DIR.glob("*.qnt")) + [f"tla/{name}" for name in sorted(
        [f"{model}.tla" for model in MODELS] + EXTENDED)]
    moved = [f"{name} is not in {COMPILED}" for name in files if name not in pinned]
    moved += [f"{name} is named in {COMPILED} and isn't there" for name in pinned if not (QUINT_DIR / name).is_file()]
    moved += [f"{name} isn't what {COMPILED} names" for name in files if name in pinned and (QUINT_DIR / name).is_file()
              and sha256(QUINT_DIR / name) != pinned[name]]
    if moved:
        stop(1, "the compiled modules aren't the compile of the Quint text as it stands: " + "; ".join(moved)
             + f". Run `{NAME} --compile` where Quint {QUINT_VERSION} and Apalache {APALACHE_VERSION} are, and commit what it writes")


def write_compiled():
    tool, why = compiler()
    if not tool:
        stop(2, f"can't compile here: {why}")
    quint, jar, version = tool
    COMPILED_DIR.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        for model in MODELS:
            (COMPILED_DIR / f"{model}.tla").write_text(compile_model(quint, model, scratch))
    for name in EXTENDED:
        (COMPILED_DIR / name).write_text(extended_module(jar, name))
    lines = [
        "# The sha256 of each Quint file under models/kernel/quint-held and of each module compiled from it, written by",
        f"# `{NAME} --compile` with Quint {version} and Apalache {APALACHE_VERSION}, and read by that runner.",
        "# Apalache.tla and Variants.tla are from that Apalache's jar (Apache License 2.0), since TLC doesn't ship them.",
    ]
    names = sorted(path.name for path in QUINT_DIR.glob("*.qnt")) + [f"tla/{name}" for name in sorted(
        [f"{model}.tla" for model in MODELS] + EXTENDED)]
    lines += [f"{name} | {sha256(QUINT_DIR / name)}" for name in names]
    COMPILED.write_text("\n".join(lines) + "\n")
    say(f"wrote {len(MODELS)} compiled modules, {len(EXTENDED)} extended modules and {COMPILED}")


def tlc_run(model, settings, workers, heap, scratch, final):
    """One TLC run of a checked-in module, as run.sh makes one. Returns what TLC found, how far, its depth and its times."""
    deadlock, constants, invariant = MODELS[model]
    constants, temporal, removed = list(constants), "", "none"
    for setting in settings:
        name, value = setting.split("=", 1)
        if name == "INVARIANT":
            invariant = value
        elif name == "PROPERTY":
            temporal = value
        elif name == "REMOVED":
            removed = value
        elif name == "DEADLOCK":
            deadlock = value == "on"
        else:
            constants.append(setting)
    run = Path(tempfile.mkdtemp(dir=scratch))
    for name in [f"{model}.tla"] + EXTENDED:
        shutil.copy(COMPILED_DIR / name, run / name)
    last = dict(setting.split("=", 1) for setting in constants)
    config = ["INIT q_init", "NEXT q_step", f"INVARIANT {invariant}"]
    config += [f"PROPERTY {temporal}"] if temporal else []
    config += [f'CONSTANT RULE_REMOVED = "{removed}"']
    config += [f"CONSTANT {name} = {value}" for name, value in last.items()]
    (run / f"{model}.cfg").write_text("\n".join(config) + "\n")
    command = ["tlc", "-workers", str(workers), "-noGenerateSpecTE", "-metadir", str(run / "states")]
    command += [] if deadlock else ["-deadlock"]
    # By default TLC checks a temporal property again and again while it searches, as time passes. For a complete pass that is
    # work done over, so a pass checks it once, on the whole graph. A run that must break it keeps the default, which breaks it
    # long before the whole graph is in. The loop it prints differs from run to run either way, so results.txt doesn't pin it.
    command += ["-lncheck", "final"] if temporal and final else []
    command += ["-config", f"{model}.cfg", f"{model}.tla"]
    started = time.monotonic()
    # TLC leaves a folder in the temporary directory each time it runs, so that is the run's own, which goes with it.
    with open(run / "tlc.out", "w") as log:
        tlc = subprocess.Popen(command, cwd=run, stdout=log, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                               env=dict(os.environ, JAVA_TOOL_OPTIONS=f"{heap} -Djava.io.tmpdir={run}"))
        timer = threading.Timer(LIMIT_SECONDS, tlc.kill)
        timer.start()
        # Waited for here, not by subprocess, so that this run's own CPU time can be told.
        _, status, usage = os.wait4(tlc.pid, 0)
        timer.cancel()
        tlc.returncode = code = os.waitstatus_to_exitcode(status)
    seconds, cpu = time.monotonic() - started, usage.ru_utime + usage.ru_stime
    text = (run / "tlc.out").read_text()
    shutil.rmtree(run, ignore_errors=True)
    if code < 0:
        when = f" at {LIMIT_SECONDS} s" if seconds >= LIMIT_SECONDS else f" by signal {-code}"
        raise NoResult(f"{model} {' '.join(settings)} was stopped{when}: no result")
    banner = re.search(r"^TLC2 Version .*$", text, re.M)
    if not banner or banner[0].strip() != TLC_VERSION:
        raise NoResult(f"TLC says {banner[0] if banner else 'nothing of its version'}, not the pinned {TLC_VERSION}")
    if "Model checking completed. No error has been found." in text and code == 0:
        states = re.findall(r"([\d,]+) distinct states found, 0 states left on queue", text)
        depth = re.search(r"depth of the complete state graph search is (\d+)", text)
        if states and depth:
            return "nothing", int(states[-1].replace(",", "")), int(depth[1]), seconds, cpu
    invariant_broken = re.search(r"^Error: Invariant (\S+) is violated", text, re.M)
    # TLC names the temporal property broken, or says only that one was, and a run checks one at most.
    temporal_broken = re.search(r"^Error: Temporal propert(?:y (\S+) was|ies were) violated", text, re.M)
    if invariant_broken:
        found = invariant_broken[1]
    elif re.search(r"^Error: Deadlock reached", text, re.M):
        found = "deadlock"
    elif temporal and temporal_broken:
        found = temporal_broken[1] or temporal
    else:
        found = None
    if found is None or code not in (11, 12, 13):
        tail = "\n".join(text.splitlines()[-30:])
        raise NoResult(f"{model} {' '.join(settings)} ended with {code} and no result:\n{tail}")
    # TLC numbers each state of the trace, and a run that ends in stuttering, or goes back to a state, numbers that too.
    return found, len(re.findall(r"^State \d+:", text, re.M)), None, seconds, cpu


def read_rows(path):
    rows = []
    for line in path.read_text().splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        model, settings, wanted, count = [field.strip() for field in line.split("|")]
        if model not in MODELS:
            stop(1, f"{path}: no model named {model}")
        settings = [] if settings == "-" else settings.split()
        if wanted == "nothing":
            pinned = re.fullmatch(r"(\d+) states(?:, depth (\d+))?", count)
        else:
            pinned = re.fullmatch(r"(\d+) states of trace|(trace not pinned)", count)
        if not pinned:
            stop(1, f"{path}: can't read {count!r}")
        depth = int(pinned[2]) if wanted == "nothing" and pinned[2] else None
        rows.append((model, settings, wanted, int(pinned[1]) if pinned[1] else None, depth))
    if not rows:
        stop(1, f"{path} names no run")
    return rows


def main():
    arguments = sys.argv[1:]
    if arguments == ["--compile"]:
        write_compiled()
        return
    if arguments == ["--larger"]:
        results = LARGER
    elif len(arguments) == 2 and arguments[0] == "--rows":
        results = Path(arguments[1]).resolve()
    elif not arguments:
        results = RESULTS
    else:
        stop(2, f"usage: {NAME} [--larger | --rows FILE | --compile]")
    if not shutil.which("tlc"):
        stop(2, "there is no tlc on PATH")
    check_hashes()
    rows = read_rows(results)
    # The larger sizes run the same modules, so only a run of results.txt, or of another file of rows, compiles them again, and
    # QUINT_HELD_COMPILE=0 compiles nothing.
    if results == LARGER or os.environ.get("QUINT_HELD_COMPILE") == "0":
        tool, why = None, "the larger sizes run the modules a run of results.txt compares"
    else:
        tool, why = compiler()
    started = time.monotonic()
    at_once, workers, heap = AT_ONCE, 4, HEAP
    with tempfile.TemporaryDirectory() as scratch, concurrent.futures.ThreadPoolExecutor(at_once) as lanes:
        # Each compile starts an Apalache server of up to 4G, so at most two run at once, and they go first.
        two = threading.Semaphore(2)

        def compile_in_turn(model):
            with two:
                return compile_model(tool[0], model, scratch)

        compiles = {model: lanes.submit(compile_in_turn, model) for model in MODELS} if tool else {}
        # A row whose trace is pinned runs on one worker, so TLC's search is breadth-first exactly and its trace the shortest. A
        # complete search counts the same on any number of workers, takes the longest, and goes first.
        order = sorted(rows, key=lambda row: row[2] != "nothing")
        futures = {id(row): lanes.submit(tlc_run, row[0], row[1], 1 if row[3] is not None and row[2] != "nothing" else workers,
                                         heap, scratch, row[2] == "nothing")
                   for row in order}
        runs = [(row, futures[id(row)]) for row in rows]
        moved, counts, unsettled, tlc_cpu = [], [], [], 0.0
        for (model, settings, wanted, count, depth), future in runs:
            label = f"{model} {' '.join(settings) or 'at its default size'}"
            try:
                found, got, got_depth, seconds, cpu = future.result()
            except NoResult as error:
                unsettled.append(f"{label}: {error}")
                continue
            tlc_cpu += cpu
            unit = "states" if wanted == "nothing" else "states of trace"
            if found != wanted:
                moved.append(f"{label}: TLC finds {found} in {got} {unit}, and {results} says {wanted}")
            elif (count is not None and got != count) or (depth is not None and got_depth != depth):
                counts.append(f"{label}: {got} {unit}{f', depth {got_depth}' if got_depth else ''}, and {results} says {count}"
                              f"{f', depth {depth}' if depth else ''}")
            else:
                say(f"{label}: {found} in {got} {unit}{f', depth {got_depth}' if got_depth else ''}, as {results} says"
                    f" ({seconds:.1f} s, {cpu:.1f} s of CPU)")
        differ = []
        for model, future in compiles.items():
            try:
                if future.result() != (COMPILED_DIR / f"{model}.tla").read_text():
                    differ.append(f"tla/{model}.tla")
            except NoResult as error:
                unsettled.append(f"tla/{model}.tla: {error}")
        if tool:
            differ += [f"tla/{name}" for name in EXTENDED if extended_module(tool[1], name) != (COMPILED_DIR / name).read_text()]
    used = resource.getrusage(resource.RUSAGE_CHILDREN)
    if moved:
        stop(1, "a result moved:\n" + "\n".join(moved + counts + unsettled))
    if counts:
        stop(1, "a count moved with every result in place:\n" + "\n".join(counts + unsettled))
    if differ:
        stop(1, f"what is checked in isn't the compile of the text: {', '.join(differ)} differ from what Quint and Apalache make here"
             + "".join(f"\n{line}" for line in unsettled))
    if unsettled:
        stop(2, "a run or a compile said nothing, so it is no result:\n" + "\n".join(unsettled))
    if not tool and results != LARGER and os.environ.get("QUINT_HELD_COMPILE") != "0":
        stop(2, f"every row ran as {results} says, but nothing was compiled here, since {why}: the compile tested nothing")
    compiled = (f"each module compiled again here, offline, and the same as what is checked in" if tool
                else f"no compile here, since {why}: the text's hashes are what {COMPILED} names")
    say(f"{len(rows)} runs as {results} says; {compiled}; {time.monotonic() - started:.0f} s of wall clock,"
        f" {used.ru_utime + used.ru_stime:.0f} s of CPU, {tlc_cpu:.0f} s of it TLC's, largest process {used.ru_maxrss // 1024} MB")


try:
    main()
except SystemExit:
    raise
except Exception as error:
    # Python's own exit code for this is 1, which says a result moved, and nothing here has said so.
    stop(2, f"this check itself failed: {error!r}")
