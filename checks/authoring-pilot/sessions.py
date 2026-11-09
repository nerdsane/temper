#!/usr/bin/env python3
"""B-15's scripted sessions: fresh agents write the three pilot apps from their plain descriptions, one skin at a time.

    sessions.py run --out <dir> --v1 <v1's source> --temper <v1's binary> --admit <command> [--rules] [--sessions 3] [--model sonnet]
    sessions.py sum --out <dir> --commit <sha> --model <id> [--rules] > checks/authoring-pilot/runs/<name>.txt
    sessions.py report

Each session is one `claude -p` with no tools, no settings and no files, from an empty directory, so all it knows is what it
is told here: the reference a skin's authors get, one small app, and the description. Each reply holding the app is one try:
a Quint file goes through the real generator and `temper-admission`, on a machine with the pinned tools, by way of `admit`, and
a v1 directory through v1's real `temper verify`. What they say goes back word for word until one passes or the tries run out.

Two sets. The plain one is the description alone, and a try passes when admission says `admitted`, which is what a bundle with
no rule and no module can come to today. With `--rules` the description also says what must always hold: the rules get real
verdicts from real solvers, and a try passes when admission stops it only at the step that hasn't landed, which is as far as a
bundle with a rule can get. Its rows are named `<app>+rules`.

This never runs on the gate: sessions cost money and differ from run to run. `report` is what the gate runs, on the rows they
left, and it is never red over a number (B-15's default).
"""

import argparse
import json
import os
import re
import shlex
import statistics
import subprocess
import sys
import tempfile
import threading
import tomllib
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
APPS = ["pages", "orders", "leave"]
SKINS = ["quint", "toml"]
# How many tries a session gets, after which it counts as failed, at this many tries and one more.
MOST_TRIES = 12
# Replies with no app in them don't count as tries, and a session stops at this many turns all the same.
MOST_TURNS = 16
RATCHET = HERE / "ratchet.txt"
RUNS = HERE / "runs"

# The words of the step that hasn't landed, as `temper-admission` says them, which is all a session with rules can come to. When
# that step lands they stop being said, and a bundle has to be admitted or refused for a reason of its own.
NOT_LANDED = "the evolution check against stored records: it has not landed, so this step can't run"
ADMITTED = "admission: admitted "

ASKED = """You write apps from plain descriptions. You have no tools and nobody to ask: decide whatever a description leaves
open, and don't ask questions. Reply with whole files only, each in a fenced block whose opening line is ```file=<name>, as
the message you get says. A checker runs on what you reply and you are shown what it says, until it passes."""

QUINT_OPENING = """Temper v2 runs apps. An app is one Quint file, and these are all the words an author gets: the library
every app imports, which ships with the kernel, then one small app.

--- temper.qnt ---
{library}
--- a small app ---
{example}
--- end ---

Write the app described below as one file called spec.qnt, and reply with it in one block opening ```file=spec.qnt.

Leave each module's two marker lines with nothing between them, as the small app does: v2's generator writes that part before
the install gate reads the file. If the gate refuses it you are shown exactly what it said. Then reply with the whole file again.
{done}

--- the description ---
{description}"""

DONE_PLAIN = """You are done when the gate admits the file. The gate can admit an app with no rule and no module today, so write no
rule and no module."""
DONE_WITH_RULES = "You are done when the gate passes it. The rules you declare get real verdicts from real solvers."

TOML_OPENING = """Temper runs apps. An app is a directory of specs: `model.csdl.xml`, one `<entity>.ioa.toml` per entity and one
`policies/<entity>.cedar` per entity. These are all the words an author gets: the guide agents get, the predicates' reference,
then one small app's specs and one policy file. The guide's interview doesn't apply here, as you have nobody to ask, and
neither do its server and its CLI: you only write the specs.

--- the guide ---
{guide}
--- docs/predicates.md ---
{predicates}
--- a small app ---
{example}
--- end ---

Write the app described below, and reply with every file of its directory, each in a block of its own opening ```file=<name>,
such as ```file=model.csdl.xml, ```file=page.ioa.toml or ```file=policies/page.cedar.

`temper verify` then checks the directory. If it fails you are shown exactly what it said. Then reply with every file again. You
are done when it passes.

--- the description ---
{description}"""

REPLY_AGAIN = """The checker said:

{said}

Change what that needs, and reply with the whole {what} again, in the same form."""
NO_FILES = "Your reply held no file in a block opening ```file=<name>. Reply with the whole {what} in that form."


def library_text():
    """The library's one normative file, as the kernel ships it."""
    source = (ROOT / "crates/temper-quint/src/library.rs").read_text()
    return re.search(r'TEXT: &str = r#"(.*?)"#;', source, re.DOTALL).group(1)


def quint_example(rules):
    """A small real app, from its first module on, so that nothing of the repository comes with it, and with no rule when
    the session is told to write none."""
    text = (ROOT / "checks/explorer/gate_apps/all_proven.qnt").read_text()
    text = text[text.index("module "):]
    return text if rules else re.sub(r"^  val .*\n\n?", "", text, flags=re.MULTILINE)


def toml_example(v1):
    specs = v1 / "reference-apps/weather-tracker/specs"
    named = [(path.name, path.read_text()) for path in sorted(specs.iterdir()) if path.is_file()]
    policy = v1 / "reference-apps/readers-writers/specs/policies/readers_writers.cedar"
    named.append(("policies/readers_writers.cedar (of another small app)", policy.read_text()))
    return "\n".join(f"--- {name} ---\n{text}" for name, text in named)


class Quint:
    name = "quint"
    what = "file"

    def __init__(self, options):
        self.admit = shlex.split(options.admit)
        self.lock = threading.Lock()
        self.rules = options.rules

    def opening(self, description):
        done = DONE_WITH_RULES if self.rules else DONE_PLAIN
        return QUINT_OPENING.format(
            library=library_text(), example=quint_example(self.rules), done=done, description=description
        )

    def try_it(self, files, directory):
        spec = files.get("spec.qnt")
        if spec is None:
            return dict(passed=False, classes=["no_spec_qnt"], said="There is no spec.qnt among the files.", share=None)
        (directory / "spec.qnt").write_text(spec)
        # One at a time: this goes to one checkout on one machine.
        with self.lock:
            done = subprocess.run(self.admit, input=spec, text=True, capture_output=True, cwd=ROOT)
        if done.returncode != 0:
            raise SystemExit(f"admit could not run ({done.returncode}): {done.stdout}{done.stderr}")
        lines = [line for line in done.stdout.splitlines() if "remote HEAD refers" not in line]
        said = [line for line in lines if not line.startswith("moves=")]
        words = "\n".join(said)
        first = said[0] if said else ""
        if first.startswith("admission: will not run") or not first.startswith("admission: "):
            raise SystemExit(f"admit gave no verdict: {done.stdout}{done.stderr}")
        read = next((line for line in lines if line.startswith("moves=")), None)
        share = None
        if read:
            counted = dict(part.split("=") for part in read.split())
            moves, with_modules = int(counted["moves"]), int(counted["moves_with_modules"])
            share = (moves - with_modules) / moves if moves else None
        passed = first.startswith(ADMITTED) or (self.rules and NOT_LANDED in first)
        return dict(passed=passed, classes=[] if passed else quint_classes(words), said=words, share=share)


def quint_classes(words):
    """A refusal's class: its typed reason, the kind of loader check, or the step that stopped it."""
    reason = re.search(r"reason: (\w+)(?:\((\w+)\))?", words)
    if reason:
        return [f"{reason.group(1)}:{reason.group(2)}" if reason.group(2) else reason.group(1)]
    checks = re.search(r"Checks\(LoaderRefusal \{ kind: (\w+).*?problem: (\w+)", words)
    if checks:
        return [f"loader:{checks.group(2)}"]
    if "a verdict for every rule: rejected" in words:
        verdicts = re.findall(r"^rule \S+ (\S+)$", words, re.MULTILINE)
        found = {f"rule:{verdict}" for verdict in verdicts if verdict.startswith("rejected")}
        found |= {f"rule:ran_out_of_{kind.replace(' ', '_')}" for kind in re.findall(r"ran out of (.+)$", words, re.MULTILINE)}
        return sorted(found - {"rule:ran_out_of_nothing"}) or ["rule:rejected"]
    if "a verdict for every rule" in words:
        return ["rule:defect"]
    if "the modules the spec names" in words:
        return ["modules_not_landed"]
    return ["other"]


class Toml:
    name = "toml"
    what = "directory"

    def __init__(self, options):
        self.v1 = Path(options.v1)
        self.temper = options.temper
        self.environment = dict(os.environ)
        if options.temper_libraries:
            self.environment["LD_LIBRARY_PATH"] = options.temper_libraries

    def opening(self, description):
        return TOML_OPENING.format(
            guide=(self.v1 / "skills/temper-developer/SKILL.md").read_text(),
            predicates=(self.v1 / "docs/predicates.md").read_text(),
            example=toml_example(self.v1),
            description=description,
        )

    def try_it(self, files, directory):
        specs = directory / "specs"
        for name, text in files.items():
            path = specs / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        done = subprocess.run(
            ["nice", "-n", "10", self.temper, "verify", "--specs-dir", str(specs)],
            text=True,
            capture_output=True,
            cwd=directory,
            env=self.environment,
            timeout=1800,
        )
        said = done.stdout + done.stderr
        passed = done.returncode == 0
        # What's past this much is more of the same, and a real author would read its end.
        words = said if len(said) < 8000 else "[...]\n" + said[-8000:]
        return dict(passed=passed, classes=[] if passed else toml_classes(said), said=words, share=toml_share(specs))


def toml_classes(said):
    """A failure's classes: each lint code and cascade level it names, and what stopped it before those."""
    classes = {f"lint:{code}" for code in re.findall(r"\[lint:error\] [^:]+: (\S+)", said)}
    classes |= {f"cascade:{level}" for level in re.findall(r"\[FAIL\] (L\d)", said)}
    for words, name in [
        ("TOML parse error", "parse_toml"),
        ("Failed to parse IOA", "parse_ioa"),
        ("Failed to parse CSDL", "parse_csdl"),
        ("CSDL model file not found", "no_csdl"),
        ("missing Cedar policy", "missing_policy"),
        ("invalid Cedar", "invalid_policy"),
        ("missing compiled WASM", "missing_module"),
        ("omposite", "composite"),
    ]:
        if words in said:
            classes.add(name)
    return sorted(classes) or ["other"]


def toml_share(specs):
    """The share of an app's actions that call no module, read from its TOML, or None if it can't be read."""
    moves, with_modules = 0, 0
    try:
        for path in specs.glob("*.ioa.toml"):
            spec = tomllib.loads(path.read_text())
            for action in spec.get("action", []):
                moves += 1
                triggers = action.get("triggers", [])
                if any(trigger.get("kind") == "wasm" or trigger.get("module") for trigger in triggers):
                    with_modules += 1
    except tomllib.TOMLDecodeError:
        return None
    return (moves - with_modules) / moves if moves else None


def files_in(reply):
    """Each block opening ```file=<name>, under a relative name with no way out of the directory."""
    found = {}
    for name, text in re.findall(r"^```file=(\S+)[ \t]*\n(.*?)^```[ \t]*$", reply, re.DOTALL | re.MULTILINE):
        if re.fullmatch(r"[\w.-]+(/[\w.-]+)*", name) and ".." not in name:
            found[name] = text
    return found


def ask(prompt, session, first, model, directory):
    """One turn of a fresh agent with nothing but what it's told, from a directory with nothing in it."""
    command = ["claude", "-p", "--safe-mode", "--tools", "", "--strict-mcp-config", "--output-format", "json"]
    command += ["--model", model, "--system-prompt", ASKED]
    command += ["--session-id", session] if first else ["--resume", session]
    done = subprocess.run(
        command, input=prompt, text=True, capture_output=True, cwd=directory, timeout=1800
    )
    if done.returncode != 0:
        raise RuntimeError(f"claude: {done.returncode}: {done.stdout[-400:]}{done.stderr[-400:]}")
    answer = json.loads(done.stdout)
    return answer.get("result", ""), answer.get("total_cost_usd", 0), sorted(answer.get("modelUsage", {}))


def one_session(skin, app, number, options):
    place = Path(options.out) / app / skin.name / str(number)
    if (place / "session.json").exists():
        return json.loads((place / "session.json").read_text())
    place.mkdir(parents=True, exist_ok=True)
    description = (HERE / "apps" / app / "description.txt").read_text()
    if options.rules:
        description += "\n" + (HERE / "apps" / app / "must-hold.txt").read_text()
    session, first = str(uuid.uuid4()), True
    prompt, tries, cost, models = skin.opening(description), [], 0.0, set()
    with tempfile.TemporaryDirectory(prefix="pilot-session-") as empty:
        for turn in range(MOST_TURNS):
            (place / f"turn-{turn}-asked.txt").write_text(prompt)
            reply, spent, used = ask(prompt, session, first, options.model, empty)
            first, cost = False, cost + spent
            models.update(used)
            (place / f"turn-{turn}-reply.txt").write_text(reply)
            files = files_in(reply)
            if not files:
                prompt = NO_FILES.format(what=skin.what)
                continue
            directory = place / f"try-{len(tries) + 1}"
            directory.mkdir(exist_ok=True)
            result = skin.try_it(files, directory)
            (directory / "said.txt").write_text(result["said"])
            tries.append(dict(passed=result["passed"], classes=result["classes"], share=result["share"], said=result["said"]))
            if result["passed"] or len(tries) >= MOST_TRIES:
                break
            prompt = REPLY_AGAIN.format(said=result["said"], what=skin.what)
    passed = bool(tries) and tries[-1]["passed"]
    ended = dict(
        app=app, skin=skin.name, number=number, session=session, passed=passed, models=sorted(models), cost=cost,
        tries=len(tries) if passed else MOST_TRIES + 1, share=tries[-1]["share"] if passed else None,
        classes=[name for attempt in tries for name in attempt["classes"]],
        last_said=tries[-1]["said"][:2000] if tries else "",
    )
    (place / "session.json").write_text(json.dumps(ended, indent=1))
    print(f"{app} {skin.name} {number}: {'passed' if passed else 'failed'} in {ended['tries']} tries, ${cost:.2f}", flush=True)
    return ended


def run(options):
    wanted = options.apps.split(",")
    skins = {"quint": Quint, "toml": Toml}
    jobs = []
    made = {name: skins[name](options) for name in options.skins.split(",")}
    with ThreadPoolExecutor(options.side_by_side) as pool:
        for app in wanted:
            for skin in made.values():
                for number in range(1, options.sessions + 1):
                    jobs.append(pool.submit(one_session, skin, app, number, options))
        failures = [job.exception() for job in jobs if job.exception()]
    for failure in failures:
        print(f"a session could not finish: {failure}", file=sys.stderr)
    return 2 if failures else 0


def row(sessions):
    """One app and skin's numbers. A session that failed counts at its most tries and one more, so a median can't hide it."""
    passed = [s for s in sessions if s["passed"]]
    classes = sorted({name for s in sessions for name in s["classes"]})
    shares = [s["share"] for s in passed if s["share"] is not None]
    return dict(
        sessions=len(sessions), passed=len(passed), tries=statistics.median(s["tries"] for s in sessions),
        spread=f"{min(s['tries'] for s in sessions)}-{max(s['tries'] for s in sessions)}", classes=len(classes),
        no_module_percent=round(100 * min(shares)) if shares else "none",
        names=",".join(classes) or "none",
    )


def row_line(app, skin, numbers):
    return f"{app} {skin} " + " ".join(f"{key}={value}" for key, value in numbers.items())


def classes_said(session, place):
    """What each refused try was refused for, read again from what was said, so that a better reading needs no new session."""
    read = quint_classes if session["skin"] == "quint" else toml_classes
    tries = sorted(place.glob("try-*/said.txt"), key=lambda path: int(path.parent.name.split("-")[1]))
    refused = tries[:-1] if session["passed"] else tries
    return [name for path in refused for name in read(path.read_text())]


def sum_up(options):
    print(f"# commit={options.commit} model={options.model} most_tries={MOST_TRIES} rules={options.rules}")
    found = []
    for path in Path(options.out).glob("*/*/*/session.json"):
        session = json.loads(path.read_text())
        session["classes"] = classes_said(session, path.parent)
        found.append(session)
    print(f"# cost_usd={sum(s['cost'] for s in found):.2f} models={','.join(sorted({m for s in found for m in s['models']}))}")
    for app in APPS:
        for skin in SKINS:
            sessions = [s for s in found if s["app"] == app and s["skin"] == skin]
            if sessions:
                print(row_line(f"{app}+rules" if options.rules else app, skin, row(sessions)))
    return 0


def read_rows(path):
    """`<app> <skin> <key>=<value> ...` lines, keyed by app and skin, and the header's settings."""
    rows, settings = {}, {}
    for line in path.read_text().splitlines():
        if line.startswith("#"):
            continue
        words = line.split()
        if len(words) >= 2 and words[0] in ("margin", "sessions_per_app"):
            settings[words[0]] = float(words[1])
        elif len(words) > 2:
            rows[(words[0], words[1])] = dict(word.split("=", 1) for word in words[2:])
    return rows, settings


def report(_options):
    """What the gate prints beside its result. A rise past the margin goes to Sesh, and a number is never red: only a row that
    is gone is."""
    if not RATCHET.exists():
        print(f"authoring-pilot: {RATCHET.name} is not there, so nothing has been measured")
        return 1
    ratchet, settings = read_rows(RATCHET)
    missing = [f"{app} {skin}" for app in APPS for skin in SKINS if (app, skin) not in ratchet]
    if missing:
        print("authoring-pilot: the ratchet has no row for " + ", ".join(missing))
        return 1
    # A run's name starts with its date, so the last holds the latest of each row it measured.
    latest = {}
    for path in sorted(RUNS.glob("*.txt")):
        rows = read_rows(path)[0]
        latest.update({key: (numbers, path.name) for key, numbers in rows.items()})
    margin = settings.get("margin", 0)
    for app in sorted({app for app, _ in ratchet}, key=lambda name: (name.endswith("+rules"), name)):
        kept, baseline = ratchet[(app, "quint")], ratchet[(app, "toml")]
        print(
            f"authoring-pilot: {app}: Quint {kept['tries']} tries ({kept['passed']}/{kept['sessions']} sessions passed), "
            f"{kept['classes']} refusal classes, {kept['no_module_percent']}% with no module; "
            f"v1 TOML {baseline['tries']} tries ({baseline['passed']}/{baseline['sessions']}), {baseline['classes']} classes"
        )
        now, where = latest.get((app, "quint"), (None, None))
        if now and float(now["tries"]) > float(kept["tries"]) + margin:
            print(
                f"authoring-pilot: for Sesh: {app} now takes {now['tries']} tries in {where}, "
                f"past the ratchet's {kept['tries']} by more than {margin:g}"
            )
    print("authoring-pilot: these numbers are reported beside the gate, and none of them is red (B-15's default)")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    running = commands.add_parser("run")
    running.add_argument("--out", required=True)
    running.add_argument("--v1", required=True)
    running.add_argument("--temper", required=True)
    running.add_argument("--temper-libraries", default="")
    running.add_argument("--admit", required=True, help="the command that runs `admit` where the pinned tools are")
    running.add_argument("--rules", action="store_true")
    running.add_argument("--sessions", type=int, default=3)
    running.add_argument("--model", default="sonnet")
    running.add_argument("--apps", default=",".join(APPS))
    running.add_argument("--skins", default=",".join(SKINS))
    running.add_argument("--side-by-side", type=int, default=4)
    running.set_defaults(act=run)
    summing = commands.add_parser("sum")
    summing.add_argument("--out", required=True)
    summing.add_argument("--commit", required=True)
    summing.add_argument("--model", required=True)
    summing.add_argument("--rules", action="store_true")
    summing.set_defaults(act=sum_up)
    reporting = commands.add_parser("report")
    reporting.set_defaults(act=report)
    options = parser.parse_args()
    return options.act(options)


if __name__ == "__main__":
    sys.exit(main())
