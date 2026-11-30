"""Whether each check's reads line holds every file cargo compiles for that check's own builds.

usage: python3 -I checks/reads-cover/cover.py <a target directory of this check's own> <temper-v2's binary>

A check with a reads line keeps its last pass while nothing it reads changes (decision 116): its kept pass,
`temper-v2 check --touched-by` and the background checks' staleness all take what it reads from `temper-v2 inputs`.
A file its build compiles that those inputs leave out can change while the old pass stands. For each check with a
reads line this finds the cargo commands in its script and in the scripts under checks/ and tools/ it names,
builds each distinct one once with --message-format=json in the target directory given, reads the dep-info rustc
writes beside each artifact of a package in this tree, and holds every file there under this tree to the check's
inputs. Six commands of temper-v2 build too, as tools/temper-v2/src says (TOOL_BUILDS): `dst`, the workspace's
temper-scenarios (dst.rs, `build`), `determinism`, every target of the workspace under every feature
(determinism.rs), and `core-build`, `crate-graph`, `no-escapes` and `ledger-check`, every target of the workspace
(structure.rs's `compiler_reads`). A build
runs in the debug profile whatever the command asks, since the profile changes no file compiled here. A command that
names no package, binary or workspace builds where it was run, such as a model under models/, so it is named as
not judged. Exit 1 is a compiled file a reads line misses, and exit 2 that this could not tell.
"""

import json
import os
import re
import subprocess
import sys

ROOT = TARGET = TOOL = None  # set by `start`, inside the run's handler

# How a script runs cargo: by name, or through a variable holding its path (tools/seeds/pinned.sh's "$cargo").
CARGO = re.compile(r'(?:^|[\s(;&|`])(?:cargo|"\$cargo"|\$cargo|"\$\{cargo\}"|\$\{cargo\})\s+(build|run|test|check|clippy)\b(.*)')
# Where a shell command's words end.
ENDS = re.compile(r"\|\||&&|;|\||\)|`|\s[0-9]?[<>]")
# What temper-v2's own commands build, in the words build_of writes: dst.rs's `build`, determinism.rs's check, and
# structure.rs's `compiler_reads`, the workspace's every target, which core-build, crate-graph and no-escapes run
# (structure.rs) and ledger-check too (ledger.rs). core-build's build of the core for no operating system compiles
# those crates' files again, for another target.
EVERY_TARGET = ("check", ("--all-targets", "--workspace"))
TOOL_BUILDS = {
    "dst": ("build", ("--bin", "temper-scenarios", "--workspace")),
    "determinism": ("check", ("--all-features", "--all-targets", "--workspace")),
    "core-build": EVERY_TARGET,
    "crate-graph": EVERY_TARGET,
    "no-escapes": EVERY_TARGET,
    "ledger-check": EVERY_TARGET,
}


def git(*args):
    said = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if said.returncode != 0:
        cannot(f"git {' '.join(args)}: {said.stderr.strip()}")
    return said.stdout


def cannot(why):
    print(f"reads-cover: could not tell: {why}")
    sys.exit(2)


def has_reads_line(text):
    return any(line.lstrip("#/ ").startswith("reads = [") for line in text.splitlines())


def run_files(text, tracked):
    """The tracked files a text runs: each named where a shell command starts, outside its comments (a path only
    named, in a message say, runs nothing)."""
    found = []
    for line in text.splitlines():
        if line.lstrip().startswith(("#", "//")):
            continue
        for match in re.finditer(r"[A-Za-z0-9_./-]+/[A-Za-z0-9_./-]+", line):
            word = match.group(0).rstrip("./")
            word = word[2:] if word.startswith("./") else word
            if word not in tracked or word in found:
                continue
            before = line[: match.start()].rstrip(" \t\"'")
            if re.search(r"(?:^|\$\(|[;(|&!]|\b(?:then|do|bash|sh|exec|source|python3 -I|python3)|\s\.)$", before) or \
                    re.search(r"(?:^|[;(|&]|\$\()\s*(?:[A-Za-z_][A-Za-z0-9_]*=\S*\s+)+$", before):
                found.append(word)
    return found


def commands(text):
    """Each cargo command in a script's text, as (subcommand, its words up to where the shell command ends, whether
    it runs after a cd, in a directory this can't tell)."""
    joined = re.sub(r"\\\n\s*", " ", text)
    found = []
    for line in joined.splitlines():
        if line.lstrip().startswith("#"):
            continue
        for match in CARGO.finditer(line):
            rest = ENDS.split(match.group(2), maxsplit=1)[0]
            elsewhere = re.search(r"\bcd\s+[^;&|]+&&[^;&|]*$", line[: match.start() + 1]) is not None
            found.append((match.group(1), tuple(word.strip("\"'") for word in rest.split()), elsewhere))
    return found


def build_of(sub, words):
    """The build a command asks for, as cargo arguments, or None when it names no package, binary or workspace."""
    kind = {"build": "build", "run": "build", "test": "test", "check": "check", "clippy": "check"}[sub]
    packages, bins, flags, features, after = [], [], [], [], None
    i = 0
    while i < len(words):
        word = words[i]
        if word == "--":
            after = words[i + 1] if i + 1 < len(words) else None
            break
        if word in ("-p", "--package") and i + 1 < len(words):
            packages.append(words[i + 1]); i += 2; continue
        if word.startswith("-p") and len(word) > 2 and not word.startswith("--"):
            packages.append(word[2:]); i += 1; continue
        if word == "--bin" and i + 1 < len(words):
            bins.append(words[i + 1]); i += 2; continue
        if word in ("--features", "-F") and i + 1 < len(words):
            features += words[i + 1].replace(",", " ").split(); i += 2; continue
        if word == "--manifest-path":
            return None, None
        if word in ("--workspace", "--all", "--all-targets", "--all-features", "--tests", "--lib", "--bins"):
            flags.append("--workspace" if word == "--all" else word)
        i += 1
    if not packages and not bins and "--workspace" not in flags or any("$" in word for word in packages + bins):
        return None, None
    args = sorted(set(f"-p {p}" for p in packages)) + sorted(set(f"--bin {b}" for b in bins)) + sorted(set(flags))
    if features:
        args.append(f"--features {','.join(sorted(set(features)))}")
    build = (kind, tuple(word for arg in args for word in arg.split(" ", 1)))
    tool = None
    if after in TOOL_BUILDS and "temper-v2" in packages:
        tool = TOOL_BUILDS[after]
    return build, tool


def builds_of(name, tracked):
    """Every build a check runs, from its script and the scripts under checks/ and tools/ it names, and the commands
    that build where this can't tell."""
    seen, texts, builds, untold = {f"checks/{name}"}, [], [], []
    with open(os.path.join(ROOT, "checks", name), errors="replace") as script:
        texts.append(script.read())
    while texts:
        text = texts.pop()
        for path in run_files(text, tracked):
            base = os.path.basename(path)
            script_like = "." not in base or base.endswith(".sh")
            if path not in seen and path.startswith(("checks/", "tools/")) and script_like:
                seen.add(path)
                with open(os.path.join(ROOT, path), errors="replace") as helper:
                    texts.append(helper.read())
        for sub, words, elsewhere in commands(text):
            build, tool = build_of(sub, words) if not elsewhere else (None, None)
            if build is None:
                untold.append(f"cargo {sub} {' '.join(words)}".strip())
                continue
            for one in (build, tool):
                if one is not None and one not in builds:
                    builds.append(one)
    return builds, untold


def compiled(build):
    """The files under this tree that cargo's dep-info names for every unit of a package in this tree it builds."""
    kind, args = build
    command = ["cargo", kind, "-q", "--locked", "--message-format=json"] + (["--no-run"] if kind == "test" else []) + list(args)
    said = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, stdin=subprocess.DEVNULL,
                          env={**os.environ, "CARGO_TARGET_DIR": TARGET})
    if said.returncode != 0:
        cannot(f"{' '.join(command)} failed: {said.stderr.strip()[-400:]}")
    files, read = set(), 0
    for line in said.stdout.splitlines():
        try:
            message = json.loads(line)
        except ValueError:
            continue
        if message.get("reason") != "compiler-artifact" or not message.get("package_id", "").startswith("path+file://"):
            continue
        dep_info = None
        for name in message.get("filenames", []):
            folder, base = os.path.split(name)
            stem = base.rsplit(".", 1)[0] if base.endswith((".rlib", ".rmeta", ".so", ".a", ".dylib")) else base
            for candidate in (stem, stem[3:] if stem.startswith("lib") else None):
                if candidate and os.path.exists(os.path.join(folder, candidate + ".d")):
                    dep_info = os.path.join(folder, candidate + ".d")
                    break
            if dep_info:
                break
            # A build script's artifact is build/<package>-<hash>/build-script-build, and cargo writes its dep-info
            # beside it under the unit's own name, build_script_build-<hash>.d. Exactly one such file is read; none, or
            # more than one, is said and the check cannot tell, so it never guesses which build it ran.
            if base == "build-script-build":
                found = sorted(f for f in os.listdir(folder) if re.fullmatch(r"build_script_build-[0-9a-f]+\.d", f))
                if len(found) != 1:
                    cannot(f"{len(found)} build_script_build-*.d beside {name}, not one: {found}")
                dep_info = os.path.join(folder, found[0])
                break
        if dep_info is None:
            cannot(f"no dep-info beside {message.get('filenames')} for {message.get('target', {}).get('name')}")
        read += 1
        with open(dep_info, errors="replace") as rules:
            text = rules.read().replace("\\\n", " ")
        for rule in text.splitlines():
            # rustc ends a unit's dep-info with `# env-dep:NAME=value` lines, which name no file.
            if rule.startswith("#") or ":" not in rule:
                continue
            for dep in rule.split(":", 1)[1].replace("\\ ", "\0").split():
                path = os.path.realpath(dep.replace("\0", " "))
                if path.startswith(ROOT + "/") and not path.startswith(TARGET + "/"):
                    files.add(os.path.relpath(path, ROOT))
    if read == 0:
        cannot(f"{' '.join(command)} named no artifact of a package in this tree")
    return files


def main():
    tracked = set(git("ls-files", "-z").split("\0"))
    names = sorted(path[len("checks/"):] for path in tracked if re.fullmatch(r"checks/\d\d-[^/]+", path))
    with_line = []
    for name in names:
        with open(os.path.join(ROOT, "checks", name), errors="replace") as script:
            if has_reads_line(script.read()):
                with_line.append(name)
    said = subprocess.run([TOOL, "inputs", *with_line], cwd=ROOT, capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if said.returncode != 0:
        cannot(f"temper-v2 inputs: {said.stderr.strip()[-400:]}")
    inputs = {}
    for line in said.stdout.splitlines():
        name, _, paths = line.partition("\t")
        inputs[name] = paths
    built, missed, untold, unnamed, judged = {}, {}, {}, [], 0
    for name in with_line:
        builds, not_told = builds_of(name, tracked)
        if not_told:
            untold[name] = not_told
        if not builds:
            continue
        if inputs.get(name) == "unnamed":
            unnamed.append(name)
            continue
        held = inputs.get(name, "").split()
        if not held:
            cannot(f"temper-v2 inputs said nothing of {name}")
        judged += 1
        covered = lambda path: any(path == one or path.startswith(one.rstrip("/") + "/") for one in held)
        for build in builds:
            if build not in built:
                built[build] = compiled(build)
            for path in sorted(built[build]):
                if not covered(path) and path not in missed.setdefault(name, {}):
                    missed[name][path] = build
    for name in sorted(missed):
        for path, (kind, args) in sorted(missed[name].items()):
            print(f"reads-cover: {name}: its reads line misses {path}, which cargo {kind} {' '.join(args)} compiles")
    for name in sorted(untold):
        print(f"reads-cover: {name}: not judged for {'; '.join(untold[name])}, which builds where it is run")
    for name in unnamed:
        print(f"reads-cover: {name}: not judged, as temper-v2 inputs can't name its inputs, so it keeps no pass")
    failing = sorted(name for name in missed if missed[name])
    print(f"reads-cover: {len(with_line)} checks have a reads line, {judged} build in this workspace "
          f"({len(built)} builds), and {len(failing)} miss a file their build compiles"
          + (f": {', '.join(failing)}" if failing else ""))
    sys.exit(1 if failing else 0)


def start():
    global ROOT, TARGET, TOOL
    if len(sys.argv) != 3:
        cannot("usage: cover.py <a target directory of this check's own> <temper-v2's binary>")
    ROOT, TARGET, TOOL = os.path.realpath(os.getcwd()), os.path.realpath(sys.argv[1]), sys.argv[2]
    main()


# Exit 1 is a miss alone: anything this didn't expect, whatever it is, is could not tell.
try:
    start()
except Exception as error:
    cannot(f"{type(error).__name__}: {error}")
