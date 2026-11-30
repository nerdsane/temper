#!/usr/bin/env python3
"""Reuse a stage's passing result when nothing that can change it has changed.

A TLC search of Model 1 reads the models, the scripts that drive it and the Quint tools. If none of
those changed since it last passed, a new run would find the same 26,949,544 states, so the gate can
show the earlier log and spend the 18 minutes elsewhere.

The key of a stage is a SHA-256 over:

    its name and command
    the contents of every file in the repository that it may read, tracked or not, outside .gitignore
    the tools: Quint, its Rust evaluator, Apalache, Java, Node and Python, and for stages that use
    Rust, rustc, cargo and the determinism linter
    the environment variables that can change a build or a search
    the machine's architecture

Any change to these makes a new key, which means a rerun. Only a pass is stored.

Stages left out of CACHED always run: cargo_test, because some of its tests measure real time, the
ownership search, because a time limit decides how far it gets, and the static checks and the build,
which take a minute or two and which cargo already reuses.

    python3 scripts/gate_cache.py STAGE     prints the key of a stage and how many files it covers
"""

from functools import lru_cache
import hashlib
import os
from pathlib import Path
import platform
import subprocess
import sys

ROOT = Path(os.environ.get("GATE_CACHE_ROOT", Path(__file__).resolve().parents[1]))

# These stages read only the models and the scripts, which scripts/gate_cache_check.py confirms.
MODELS_ONLY = {"messaging_models_scenarios", "messaging_models_races", "messaging_models_removals",
               "messaging_models_ends", "messaging_models_exhaustive", "messaging_controls", "timers_models", "api_models"}
# These run the simulator as well, so they depend on everything except the prose.
WHOLE_TREE = {"conformance", "storage_models", "storage_conformance", "execution_models",
              "execution_conformance", "messaging_refinement", "messaging_conformance", "timers_conformance",
              "actor_conformance"}
CACHED = MODELS_ONLY | WHOLE_TREE

ENVIRONMENT = ("RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_LINKER", "CARGO_BUILD_RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS",
               "TEMPERD_S3_TEST_BUCKET", "JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS", "NODE_OPTIONS",
               "MESSAGING_TLC_PORT", "MESSAGING_TLC_HEAP", "DETERMINISM_DRIVER_PATH")
QUINT_HOME = Path.home() / ".quint"


def files_of(stage):
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "-z"], cwd=ROOT, check=True,
                            stdout=subprocess.PIPE).stdout.decode().split("\0")
    # Python's compiled copies appear during a run and say nothing the source does not.
    names = sorted(name for name in listed if name and "__pycache__/" not in name)
    if stage in MODELS_ONLY:
        return [name for name in names if name.startswith(("models/", "scripts/"))]
    return [name for name in names if not (name.startswith("docs/") or name.endswith(".md"))]


def add_file(digest, path):
    digest.update(str(path).encode() + b"\0")
    if path.is_file():
        with open(path, "rb") as f:
            while chunk := f.read(1 << 20):
                digest.update(chunk)
    digest.update(b"\0")


def add_output(digest, command):
    """The output of a version command, or the fact that it failed."""
    try:
        p = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
        digest.update(" ".join(command).encode() + b"\0" + p.stdout + str(p.returncode).encode() + b"\0")
    except (OSError, subprocess.TimeoutExpired) as e:
        digest.update(" ".join(command).encode() + b"\0" + type(e).__name__.encode() + b"\0")


@lru_cache(maxsize=None)
def tools_of(uses_rust):
    digest = hashlib.sha256()
    for command in (["quint", "--version"], ["node", "--version"], ["java", "-version"], ["python3", "--version"]):
        add_output(digest, command)
    for path in sorted(QUINT_HOME.rglob("*")):
        if path.is_file():
            add_file(digest, path)
    if uses_rust:
        for command in (["rustc", "-vV"], ["cargo", "-V"]):
            add_output(digest, command)
        driver = os.environ.get("DETERMINISM_DRIVER_PATH")
        if driver:
            add_file(digest, Path(driver))
        add_file(digest, Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "config.toml")
    return digest.hexdigest()


def key(stage, command):
    """The key of a stage, or None if it always runs."""
    if stage not in CACHED:
        return None
    digest = hashlib.sha256()
    digest.update(f"{stage}\0{' '.join(command)}\0{platform.machine()}\0".encode())
    for name in ENVIRONMENT:
        digest.update(f"{name}={os.environ.get(name, '')}\0".encode())
    digest.update(tools_of(stage in WHOLE_TREE).encode())
    for name in files_of(stage):
        add_file(digest, ROOT / name)
    return digest.hexdigest()


def lookup(store, value):
    path = Path(store) / f"{value}.log"
    return path.read_bytes() if path.exists() else None


def remember(store, value, log):
    Path(store).mkdir(parents=True, exist_ok=True)
    path = Path(store) / f"{value}.log"
    partial = path.with_suffix(f".{os.getpid()}.part")
    partial.write_bytes(log)
    partial.replace(path)


def main():
    stage = sys.argv[1]
    print(key(stage, []), len(files_of(stage)))


if __name__ == "__main__":
    main()
