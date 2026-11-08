#!/usr/bin/env python3
"""Plant one bug at a time in a scratch copy and record which test type notices.

Written tests, storms, model-based runs and trace validation each run regardless of the
others, so the table shows what each one catches alone, including what nothing catches.
A bug the storm tests miss also gets a longer soak, which shows whether storms cannot
reach it or only rarely do. Nothing here touches the checkout. For trace validation the
scratch copy's capture commands run the audit in record-only mode and keep the journal
of a run that stopped.

    python3 scripts/planted_bugs.py --work DIR [--workers 5] [--soak 5000] [--only SLUG ...]
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import threading

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import storage_conformance as sc

ROOT = sc.ROOT
CORE = "crates/storage/src/core.rs"
DB = "crates/storage/src/db.rs"
LTX = "crates/storage/src/ltx.rs"
LZ4 = "crates/storage/src/lz4_block.rs"
NAMES = "crates/storage/src/names.rs"
NODE = "crates/storage/src/node.rs"

# (group, slug, what is wrong, [(file, old, new), ...])
BUGS = [
    ("Upload", "durable-before-confirmed", "Durable is reported when the upload is sent", [
        (CORE, "        self.send(now, a, Sending::Upload, operation);\n",
         """        self.send(now, a, Sending::Upload, operation);
        if let Some(txid) = self.held(a).and_then(|s| s.files.front()).map(|f| f.txid) {
            self.out.push(Effect::Durable {
                activation: a.clone(),
                txid,
            });
        }
"""),
    ]),
    ("Upload", "skip-a-txid", "The file after TXID 2 is numbered 4", [
        (CORE, "Some((s.built_txid + 1, force_snapshot || due))",
         "Some((if s.built_txid == 2 { 4 } else { s.built_txid + 1 }, force_snapshot || due))"),
    ]),
    ("Upload", "first-file-plain", "TXID 1 is stored under a plain file's name", [
        (CORE, "snapshot: file.snapshot,\n        };\n        let operation = Operation::put_checked(",
         "snapshot: file.snapshot && file.txid != 1,\n        };\n        let operation = Operation::put_checked("),
    ]),
    ("Restore", "previous-epoch-only", "A restore reads only the epoch before its own", [
        (CORE, "let listed = std::mem::take(seen);",
         "let listed: Vec<Name> = std::mem::take(seen).into_iter().filter(|n| n.epoch + 1 == a.epoch).collect();"),
    ]),
    ("Restore", "apply-across-gap", "A restore carries on past a missing TXID", [
        (NAMES, "if file.txid != want || doubled {", "if doubled {"),
        (LTX, "if previous.is_some_and(|txid: u64| f.txid != txid + 1) {", "if previous.is_some_and(|txid: u64| txid == u64::MAX) {"),
        (LTX, "} else if f.pre_apply != sums.rolling() {", "} else if f.pre_apply == 0 {"),
        (LTX, "if f.post_apply != sums.rolling() {", "if f.post_apply == 0 {"),
    ]),
    ("Restore", "most-files-wins", "A restore picks the epoch with the most files", [
        (NAMES, """    let epoch = listed
        .iter()
        .filter(|n| n.txid == 1)
        .map(|n| n.epoch)
        .max()?;
""", """    let epoch = listed
        .iter()
        .filter(|n| n.txid == 1)
        .map(|n| n.epoch)
        .max_by_key(|e| listed.iter().filter(|n| n.epoch == *e).count())?;
"""),
    ]),
    ("Reuse", "marker-survives-restart", "The reuse marker is kept on disk across a restart", [
        (CORE, "    /// The epoch this process last evicted `actor` at. For observers only.\n",
         """    pub fn remember_reuse(&mut self, actor: &str, epoch: u64) {
        self.reuse.insert(actor.to_owned(), epoch);
    }
    /// The epoch this process last evicted `actor` at. For observers only.
"""),
        (NODE, """            OwnerEffect::Restore(a) => {
""", """            OwnerEffect::Restore(a) => {
                let marker = self.disk.files.read(&format!("{}.reuse", self.dir(&a.actor)));
                if let Ok(epoch) = String::from_utf8_lossy(&marker).parse::<u64>() {
                    self.storage.remember_reuse(&a.actor, epoch);
                }
"""),
        (NODE, """            OwnerEffect::Evicted(a) => {
""", """            OwnerEffect::Evicted(a) => {
                let marker = format!("{}.reuse", self.dir(&a.actor));
                let _ = self.disk.files.write(&marker, a.epoch.to_string().as_bytes());
"""),
    ]),
    ("Reuse", "reuse-after-other-owner", "Reuse ignores claims since the eviction", [
        (CORE, "marker.is_some_and(|e| e.checked_add(1) == Some(a.epoch))", "marker.is_some()"),
    ]),
    ("Capturer", "read-past-commit-mark", "The capturer reads frames with no commit after them", [
        (DB, "self.mark = wal.committed();", "self.mark = wal.frames.len();"),
    ]),
    ("Capturer", "checkpoint-uncopied", "A checkpoint runs on frames not yet copied", [
        (DB, "if !self.reading || self.captured < self.mark || self.read_wal().salts != self.salts {",
         "if !self.reading || self.read_wal().salts != self.salts {"),
    ]),
    ("Capturer", "checkpoint-after-reset", "A checkpoint runs after the log was reset under the reader", [
        (DB, "if !self.reading || self.captured < self.mark || self.read_wal().salts != self.salts {",
         "if !self.reading || self.captured < self.mark {"),
    ]),
    ("Capturer", "ignore-wal-reset", "The capturer keeps its position across a log reset", [
        (DB, "        if wal.salts != self.salts {\n            self.captured = 0;\n        }\n", ""),
    ]),
    ("Capturer", "keep-oldest-page", "A file keeps a page's oldest version", [
        (DB, "pages.insert(f.page, page);", "pages.entry(f.page).or_insert(page);"),
    ]),
    ("Binding", "guess-next-txid", "A reply is bound to the next TXID when it is handled", [
        (CORE, """        s.unbound.push_back((reply, seq));
        self.bind(a);
""", """        let txid = s.built_txid + 1;
        self.out.push(Effect::Bound {
            activation: a.clone(),
            reply,
            txid,
        });
"""),
    ]),
    ("Format", "rolling-not-checked", "A rebuild does not check the rolling checksums", [
        (LTX, "} else if f.pre_apply != sums.rolling() {", "} else if f.pre_apply == 0 {"),
        (LTX, "if f.post_apply != sums.rolling() {", "if f.post_apply == 0 {"),
    ]),
    ("Format", "rolling-table-not-updated", "A change file's post-apply checksum leaves out its pages", [
        (DB, "sums.apply(db_pages, &pages);\n            ChangeFile {", "sums.apply(db_pages, &BTreeMap::new());\n            ChangeFile {"),
    ]),
    ("Format", "file-checksum-not-checked", "A decoder does not check the file checksum", [
        (LTX, "if file_checksum != CHECKSUM_FLAG | digest.finalize() {", "if file_checksum == 0 && digest.finalize() == 0 {"),
    ]),
    ("Format", "compressor-keeps-history", "The compressor's table survives from the block before", [
        (LZ4, "        self.in_use.fill(0);\n", ""),
    ]),
    ("Node", "response-to-wrong-core", "A storage response is delivered to ownership", [
        (NODE, "vec![Work::Storage(StorageEvent::Completed(id, r))]", "vec![Work::Owner(OwnerEvent::Completed(id, r))]"),
    ]),
    ("Node", "drop-bound", "A Bound never reaches ownership", [
        (NODE, """                work.push_back(Work::Owner(OwnerEvent::Handled {
                    activation,
                    reply,
                    observed_txid: txid,
                }));
""", "                let _ = activation;\n"),
    ]),
    ("Node", "drop-durable", "A Durable never reaches ownership", [
        (NODE, "                work.push_back(Work::Owner(OwnerEvent::Durable { activation, txid }));\n",
         "                let _ = activation;\n"),
    ]),
    ("Node", "unload-keeps-uploading", "An unload does not stop the storage core", [
        (NODE, """                out.push(Output::CloseDb(actor.clone()));
                work.push_back(Work::Storage(StorageEvent::Discard(actor.clone())));
""", "                out.push(Output::CloseDb(actor.clone()));\n"),
    ]),
]

BIN = "crates/dst/src/bin/temperd-dst.rs"
# The scratch copy's captures keep going past what the audit sees, and keep the journal.
HARNESS = [
    (BIN, """    let mut c = Cluster::new();
    c.record_storage_observations(ACTOR)?;
    let run = storage_schedule(&mut c, name);
    save(schedule, &c.trace)?;
    run?;
""", """    let mut c = Cluster::new();
    c.audit.record_only = true;
    c.record_storage_observations(ACTOR)?;
    let run = storage_schedule(&mut c, name);
    save(schedule, &c.trace)?;
    println!("{run:?}");
"""),
    (BIN, """    let mut c = Cluster::new();
    c.record_pipeline_observations(ACTOR)?;
    let run = scenarios::pipeline_tour(&mut c, seed.parse().map_err(|_| USAGE)?);
    save(schedule, &c.trace)?;
    run?;
""", """    let mut c = Cluster::new();
    c.audit.record_only = true;
    c.record_pipeline_observations(ACTOR)?;
    let run = scenarios::pipeline_tour(&mut c, seed.parse().map_err(|_| USAGE)?);
    save(schedule, &c.trace)?;
    println!("{run:?}");
"""),
]

STORAGE_NAMES = ["evict", "restart", "gap", "superseded", "read-during-check", *map(str, range(8))]
PIPELINE_SEEDS = list(map(str, range(8)))
LIMIT = 1800


def replace(text, old, new, where):
    if text.count(old) != 1:
        raise SystemExit(f"{where}: expected one match of {old!r}, found {text.count(old)}")
    return text.replace(old, new)


def patch(root, edits):
    for name, old, new in edits:
        path = root / name
        path.write_text(replace(path.read_text(), old, new, name))


class Copy:
    """A scratch checkout with its own build directory."""

    def __init__(self, work, index):
        self.root = work / f"copy-{index}"
        shutil.rmtree(self.root, ignore_errors=True)
        shutil.copytree(ROOT, self.root, ignore=shutil.ignore_patterns("target", ".git", ".claude", "__pycache__"))
        patch(self.root, HARNESS)
        self.env = dict(os.environ, CARGO_TARGET_DIR=str(self.root / "target"), CARGO_TERM_COLOR="never")
        self.binary = self.root / "target" / "debug" / "temperd-dst"

    def run(self, *args, timeout=LIMIT):
        try:
            return subprocess.run(list(map(str, args)), cwd=self.root, env=self.env, capture_output=True, text=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            return None

    def cargo_test(self, *selection):
        p = self.run("cargo", "test", "--no-fail-fast", "-p", "temperd-storage", "-p", "temperd-dst", *selection, "--", "--test-threads=1")
        if p is None:
            return f"no result in {LIMIT} s"
        if not p.returncode:
            return None
        failed = sorted({line.split()[1] for line in p.stdout.splitlines() if line.startswith("test ") and line.endswith("FAILED")})
        if failed:
            return f"{len(failed)}: {', '.join(failed[:4])}"
        return "\n".join((p.stdout + p.stderr).splitlines()[-3:])[:300]

    def written(self):
        return self.cargo_test("--lib", "--test", "actor_db", "--test", "ltx_vectors", "--test", "storage", "--test", "ownership")

    def storm(self):
        return self.cargo_test("--test", "storm")

    def soak(self, seeds):
        p = self.run(self.binary, "soak", seeds, 1000, timeout=2 * LIMIT)
        if p is None:
            return f"no result in {2 * LIMIT} s"
        if not p.returncode:
            return None
        return (p.stderr.strip().splitlines() or ["failed"])[0][:220]

    def model_based(self, traces):
        failures = {}
        for command, paths in traces.items():
            for path in paths:
                p = self.run(self.binary, command, path, timeout=300)
                if p is None:
                    failures.setdefault(command, []).append((path.name, "no result in 300 s"))
                elif p.returncode:
                    failures.setdefault(command, []).append((path.name, p.stderr.strip().splitlines()[-1][:220] if p.stderr.strip() else "failed"))
        if not failures:
            return None
        return "; ".join(f"{c} {len(f)}/{len(traces[c])}: {f[0][1]}" for c, f in failures.items())

    def journals(self, out):
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        rejected, unreadable, first = 0, 0, None
        total = len(STORAGE_NAMES) + len(PIPELINE_SEEDS)
        cases = [("capture-storage", n, sc.parse_storage, sc.STORAGE) for n in STORAGE_NAMES]
        cases += [("capture-pipeline", n, sc.parse_pipeline, sc.PIPELINE) for n in PIPELINE_SEEDS]
        for command, name, parse, validator in cases:
            label = f"{command}-{name}"
            path = out / f"{label}.observations.json"
            self.run(self.binary, command, name, out / f"{label}.schedule.json", path, timeout=300)
            if not path.exists():
                unreadable += 1
                continue
            try:
                events = parse(json.loads(path.read_text()))
            except (sc.Failure, ValueError) as e:
                unreadable += 1
                first = first or f"{label}: journal unreadable: {e}"
                continue
            # The first rejection is worth locating. After that, only the count matters.
            if first is None:
                at = validator.smallest_rejected(out / label, events)
                if at is not None:
                    rejected += 1
                    first = f"{label}: fact {at}: { {k: v for k, v in events[at].items() if v not in (0, [], False)} }"
            elif not validator.accepted(out / label, events):
                rejected += 1
        if rejected:
            return f"{rejected}/{total}: {first}"
        if unreadable:
            return f"no fact rejected; {unreadable}/{total} runs left no readable journal: {first or ''}"
        return None

    def gates(self, traces, out, soak_seeds=0):
        build = self.run("cargo", "build", "-p", "temperd-dst", "--bins")
        if build is None or build.returncode:
            raise SystemExit(f"a planted bug did not build:\n{build and build.stderr[-1500:]}")
        found = {
            "written": self.written(),
            "storm": self.storm(),
            "model_based": self.model_based(traces),
            "trace_validation": self.journals(out),
        }
        found["soak"] = self.soak(soak_seeds) if soak_seeds and not found["storm"] else None
        return found


def traces(work):
    out = work / "traces"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    result = {}
    for command, spec, scenarios in [
        ("drive-storage", "storage_mbt", "storage_mbt_scenarios"),
        ("drive-pipeline", "storage_pipeline_mbt", "storage_pipeline_mbt_scenarios"),
    ]:
        result[command] = [*sc.generate(spec, 40, 90, 43, out / spec), *sc.fixed_schedules(scenarios, out)]
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--workers", type=int, default=5)
    p.add_argument("--soak", type=int, default=5000)
    p.add_argument("--only", nargs="*")
    args = p.parse_args()
    args.work = args.work.resolve()
    args.work.mkdir(parents=True, exist_ok=True)
    chosen = [b for b in BUGS if not args.only or b[1] in args.only]
    # Every pattern must match before anything slow starts.
    for _, slug, _, edits in chosen:
        for name, old, _ in edits:
            replace((ROOT / name).read_text(), old, "", f"{slug}: {name}")
    for name, old, _ in HARNESS:
        replace((ROOT / name).read_text(), old, "", name)
    schedule = traces(args.work)
    print("traces:", {k: len(v) for k, v in schedule.items()}, flush=True)

    free = queue.Queue()
    for i in range(args.workers):
        free.put(Copy(args.work, i))
    lock = threading.Lock()
    results = args.work / "results.jsonl"

    def record(entry):
        with lock:
            with results.open("a") as f:
                f.write(json.dumps(entry) + "\n")
            print(entry["slug"], {k: v for k, v in entry["found"].items() if v} or "NOTHING NOTICED", flush=True)

    def baseline():
        copy = free.get()
        found = copy.gates(schedule, args.work / "journals-baseline")
        free.put(copy)
        if any(found.values()):
            raise SystemExit(f"the unchanged code does not pass: {found}")
        record({"group": "", "slug": "baseline", "found": found})

    def plant(bug):
        group, slug, what, edits = bug
        copy = free.get()
        originals = {name: (copy.root / name).read_text() for name, _, _ in edits}
        try:
            patch(copy.root, edits)
            found = copy.gates(schedule, args.work / f"journals-{slug}", args.soak)
            record({"group": group, "slug": slug, "what": what, "found": found})
        finally:
            for name, text in originals.items():
                (copy.root / name).write_text(text)
            free.put(copy)

    baseline()
    with ThreadPoolExecutor(args.workers) as pool:
        for future in [pool.submit(plant, bug) for bug in chosen]:
            future.result()


if __name__ == "__main__":
    main()
