#!/usr/bin/env python3
"""Plant one timer bug at a time in a scratch copy and record which test type notices.

Each test type runs regardless of the others, so the table shows what each one catches alone,
including what nothing catches. A bug the storms miss also gets a soak, which shows whether storms
cannot reach it or only rarely do. Nothing here touches the checkout. For trace validation the
scratch copy's capture commands run the audit in record-only mode and keep the journal of a run
that stopped.

    python3 scripts/timers_planted_bugs.py --work DIR [--workers 5] [--soak 1000] [--only SLUG ...]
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
import timers_conformance as tc
import timers_seeds
from planted_bugs import LIMIT, NotBuilt, end_run, must_compile, patch, replace, run_group
from storage_conformance import ROOT, generate

TIMERS = "crates/timers/src/core.rs"
NAMES = "crates/timers/src/names.rs"
CORE = "crates/execution/src/core.rs"
RUN = "crates/execution/src/run.rs"
DB = "crates/storage/src/db.rs"
BIN = "crates/dst/src/bin/temperd-dst.rs"

PLAN = "Bugs the plan names"
RULES = "Rule removals in Rust"

# (group, slug, what is wrong, [(file, old, new), ...])
BUGS = [
    (PLAN, "local-offset", "The minute uses a local offset", [
        (TIMERS, "minute_ms: names::minute_of(earliest.min(names::MAX_DEADLINE_MS)),",
         "minute_ms: names::minute_of(earliest.min(names::MAX_DEADLINE_MS) + 3_600_000),"),
    ]),
    (PLAN, "scan-stops-early", "A scan stops one minute early", [
        (TIMERS, "if name.minute_ms > now.wall_ms {", "if name.minute_ms + 60_000 > now.wall_ms {"),
    ]),
    (PLAN, "scan-drops-token", "A scan drops the continuation token", [
        (TIMERS, "if let Some(token) = next {", "if let Some(token) = next.filter(|_| false) {"),
    ]),
    (PLAN, "failed-put-stored", "A failed entry PUT counts as stored", [
        (TIMERS, "Response::Stored { .. } | Response::Conflict => {\n                self.out.push(Effect::EntryStored { work: put.work });",
         "Response::Stored { .. } | Response::Conflict | Response::Failed(_) => {\n                self.out.push(Effect::EntryStored { work: put.work });"),
    ]),
    (PLAN, "conflict-fails", "A conflict on an entry PUT fails the handler", [
        (TIMERS, "Response::Stored { .. } | Response::Conflict => {\n                self.out.push(Effect::EntryStored { work: put.work });",
         "Response::Conflict => {\n                self.out.push(Effect::EntryFailed { work: put.work });\n            }\n            Response::Stored { .. } => {\n                self.out.push(Effect::EntryStored { work: put.work });"),
    ]),
    (PLAN, "sequence-resets", "The sequence resets after a rebuild", [
        (TIMERS, "                a.open = None;\n                // A rebuild drops",
         "                a.open = None;\n                a.next_sequence = 1;\n                // A rebuild drops"),
    ]),
    (PLAN, "earliest-stale", "The core's earliest deadline is not updated after a rollback's rebuild", [
        (TIMERS, "                self.reached.hit(Probe::RebuildKeptSequence);\n                a.earliest_ms = change.earliest_ms;\n",
         "                self.reached.hit(Probe::RebuildKeptSequence);\n"),
    ]),
    (PLAN, "electing-stays-set", "A scanner read's answer leaves the election marked as running", [
        (TIMERS, "    fn scanner_read(&mut self, now: Now, response: Response) {\n        self.electing = false;\n",
         "    fn scanner_read(&mut self, now: Now, response: Response) {\n"),
    ]),
    (PLAN, "retire-at-commit", "A retire goes out at the commit", [
        (CORE, "        self.out.push(Effect::Hold {\n            activation,\n            ticket,\n            message,\n            seq,\n            retire,\n        });\n",
         "        self.out.push(Effect::Retire(retire.clone()));\n        self.out.push(Effect::Hold {\n            activation,\n            ticket,\n            message,\n            seq,\n            retire: vec![],\n        });\n"),
    ]),
    (PLAN, "attempt-in-memory", "A failure's attempt is not saved", [
        (DB, "retries_left = retries_left - 1, attempt = attempt + 1,", "retries_left = retries_left - 1,"),
    ]),
    (PLAN, "current-no-flag", "A library write of the current entry does not set the write flag", [
        (DB, "    pub fn set_current_entry(&mut self, current: Option<&str>) -> Result {\n        self.writable()?;\n        self.db.wrote = true;\n",
         "    pub fn set_current_entry(&mut self, current: Option<&str>) -> Result {\n        self.writable()?;\n"),
    ]),
    (PLAN, "scan-stops-at-junk", "A scan stops at a key it cannot parse", [
        (TIMERS, "                self.reached.hit(Probe::SkippedKey);\n                continue;\n",
         "                self.reached.hit(Probe::SkippedKey);\n                self.scan.listing = false;\n                return;\n"),
    ]),
    (PLAN, "reconcile-no-test", "A reconcile skips its test at run start", [
        (RUN, "if Timers::needs_reconcile(&summary(slot)?, now) {", "if Timers::needs_reconcile(&summary(slot)?, now) || true {"),
    ]),
    (PLAN, "slash-not-encoded", "An actor name with a slash is not encoded", [
        (NAMES, "        actor_segment(&name.actor),\n", "        name.actor,\n"),
    ]),
    (PLAN, "wake-in-mailbox", "A wake takes a mailbox place", [
        (CORE, "        s.woken = true;\n        if s.stage == Stage::Waiting {\n            self.enqueue(now_ms, &actor);\n        }\n",
         "        s.woken = true;\n        s.mailbox.push_back(Message {\n            id: u64::MAX,\n            actor: actor.clone(),\n            body: vec![],\n            limit_ms: None,\n            may_wait_for_room: true,\n        });\n        if s.stage == Stage::Waiting {\n            self.enqueue(now_ms, &actor);\n        }\n"),
    ]),
    (PLAN, "reconcile-beside-handler", "A reconcile runs while a handler runs", [
        (CORE, "        if s.stage != Stage::Ready || s.run.is_some() || s.log_full(&config) {\n",
         "        if s.stage != Stage::Ready || (s.run.is_some() && !s.reconcile) || s.log_full(&config) {\n"),
    ]),
    (PLAN, "backoff-on-monotonic", "The backoff uses the monotonic clock", [
        (RUN, "let deadline = now.wall_ms.saturating_add(wait);", "let deadline = now.mono_ms.saturating_add(wait);"),
    ]),
    # ---- The model's rule switches, in Rust ----
    (RULES, "entry-with-file", "ENTRY_WITH_FILE: a commit does not wait for its entry", [
        (CORE, "        if wait {\n            run.holding_entry = true;\n        } else {\n", "        if false && wait {\n            run.holding_entry = true;\n        } else {\n"),
    ]),
    (RULES, "skip-entry-on-earlier", "SKIP_ENTRY_ON_EARLIER: an earlier deadline gets no new entry", [
        (TIMERS, "let covered = old_minute.is_some_and(|m| names::covers(m, earliest));", "let covered = old_minute.is_some();"),
    ]),
    (RULES, "entry-rounds-up", "ENTRY_ROUNDS_UP: an entry's minute rounds up", [
        (TIMERS, "minute_ms: names::minute_of(earliest.min(names::MAX_DEADLINE_MS)),",
         "minute_ms: names::minute_of(earliest.min(names::MAX_DEADLINE_MS)) + 60_000,"),
    ]),
    (RULES, "wake-deletes-at-once", "WAKE_DELETES_AT_ONCE: a wake from another entry deletes it with no check", [
        (TIMERS, "            self.out.push(Effect::Cleanup {\n                activation: a.activation.clone(),\n                entry,\n            });\n",
         "            self.delete(now, entry);\n"),
    ]),
    (RULES, "reuse-name", "REUSE_NAME_AFTER_ROLLBACK: a rollback gives its name back", [
        (TIMERS, "        let taken = a.open.take_if(|(open, _)| *open == work);\n        if let Some((_, key)) = taken {\n",
         "        let taken = a.open.take_if(|(open, _)| *open == work);\n        if let Some((_, key)) = taken {\n            a.next_sequence -= 1;\n"),
    ]),
    (RULES, "cleanup-on-arrival", "CLEANUP_ON_ARRIVAL: a cleanup does not look at the saved name", [
        (RUN, "if summary(slot)?.current.as_deref() == Some(entry) {", "if summary(slot)?.current.as_deref() == Some(entry) && false {"),
    ]),
    (RULES, "fire-early", "FIRE_EARLY: a timer runs before its deadline", [
        (RUN, "slot.call(false, |txn| txn.next_due_timer(now_ms))", "slot.call(false, |txn| txn.next_due_timer(now_ms.saturating_add(60_000)))"),
    ]),
    (RULES, "any-order", "ANY_ORDER: the latest due deadline runs first", [
        (DB, '"SELECT {TIMER_COLUMNS} FROM _temperd_timers WHERE deadline_ms <= ?1\n                     ORDER BY deadline_ms, name LIMIT 1"',
         '"SELECT {TIMER_COLUMNS} FROM _temperd_timers WHERE deadline_ms <= ?1\n                     ORDER BY deadline_ms DESC, name LIMIT 1"'),
    ]),
    (RULES, "keep-row", "KEEP_ROW_AFTER_FIRE: a success leaves its row", [
        (RUN, "Ok(()) => ctx.fired(&firing).and_then(|()| ctx.note_change()),", "Ok(()) => ctx.note_change(),"),
    ]),
    (RULES, "no-retry-spend", "NO_RETRY_SPEND: a failure spends no retry", [
        (DB, "retries_left = retries_left - 1, attempt = attempt + 1,", "attempt = attempt + 1,"),
    ]),
    (RULES, "retry-forever", "RETRY_FOREVER: no retries left does not end it", [
        (RUN, "if row.retries_left == 0 {", "if false {"),
    ]),
    (RULES, "retry-not-first", "RETRY_NOT_FIRST: a message goes ahead of a retry run", [
        (CORE, "let library = if let Some(firing) = s.retry.take() {", "let library = if s.mailbox.is_empty() && s.retry.is_some() {\n            s.retry.take().map(LibraryRun::Retry)\n        } else if !s.mailbox.is_empty() {\n            None\n        } else if let Some(firing) = s.retry.take() {"),
    ]),
    (RULES, "no-backoff", "NO_BACKOFF: a retry does not wait", [
        (RUN, "let deadline = now.wall_ms.saturating_add(wait);", "let deadline = now.wall_ms.saturating_add(wait * 0);"),
    ]),
    (RULES, "timers-first", "TIMERS_FIRST: a timer never gives way to a message", [
        (CORE, "(false, true) if s.last_turn == Turn::Timer => RunKind::Message,\n", ""),
    ]),
    (RULES, "messages-first", "MESSAGES_FIRST: a message never gives way to a timer", [
        (CORE, "                (false, true) if s.last_turn == Turn::Timer => RunKind::Message,\n                (false, true) => RunKind::Timer,\n",
         "                (false, true) => RunKind::Message,\n"),
    ]),
    (RULES, "scanner-never-replaced", "SCANNER_NEVER_REPLACED: an expired record is never taken", [
        (TIMERS, "Ok(record) if record.expires_ms > now.wall_ms => {", "Ok(_) => {"),
    ]),
    (RULES, "scan-from-now", "SCAN_FROM_NOW: a new scanner starts at this minute", [
        (TIMERS, "        self.send(now, Operation::list(names::PREFIX, None), Pending::List);\n",
         "        let from = names::entry_key(&EntryName {\n            minute_ms: names::minute_of(now.wall_ms),\n            actor: String::new(),\n            epoch: 0,\n            sequence: 0,\n        });\n        self.send(now, Operation::list(names::PREFIX, Some(from)), Pending::List);\n"),
    ]),
    (RULES, "delete-on-wake", "DELETE_ENTRY_ON_WAKE: a wake removes its entry", [
        (TIMERS, "                    self.scan.sent += 1;\n", "                    self.scan.sent += 1;\n                    self.delete(now, key.clone());\n"),
    ]),
]

# The scratch copy's captures keep going past what the audit sees, and keep the journal.
HARNESS = [
    (BIN, "    let mut cluster = Cluster::new();\n    let result = tour(&mut cluster, seed);\n    save(schedule, &cluster.trace)?;\n    result?;\n",
     "    let mut cluster = Cluster::new();\n    cluster.audit.record_only = true;\n    let result = tour(&mut cluster, seed);\n    save(schedule, &cluster.trace)?;\n    println!(\"{result:?}\");\n"),
]

JOURNALS = 12
TIME_LIMIT = 300
TRACES = 30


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
        return run_group(args, self.root, self.env, timeout)

    def cargo_test(self, *selection):
        p = self.run("cargo", "test", "--no-fail-fast", *selection)
        self.last_output = (p.stdout + p.stderr) if p is not None else ""
        if p is None:
            return f"no result in {LIMIT} s"
        if not p.returncode:
            return None
        must_compile(p)
        failed = sorted({line.split()[1] for line in p.stdout.splitlines() if line.startswith("test ") and line.endswith("FAILED")})
        if failed:
            return f"{len(failed)}: {', '.join(failed[:4])}"
        return "\n".join((p.stdout + p.stderr).splitlines()[-3:])[:300]

    def unit(self):
        return self.cargo_test("-p", "temperd-timers", "-p", "temperd-execution", "--lib", "--test", "core", "--test", "names", "--", "--test-threads=1")

    def written(self):
        # F7 at full size takes minutes, and the storms cover its rules.
        return self.cargo_test("-p", "temperd-dst", "--test", "timers", "--test", "actor_db", "--", "--test-threads=1", "--skip", "f7_")

    def storm(self):
        return self.cargo_test("-p", "temperd-dst", "--test", "timers_storm", "--", "--test-threads=1")

    def soak(self, seeds):
        build = self.run("cargo", "build", "--release", "-p", "temperd-dst", "--bins")
        if build is None or build.returncode:
            raise NotBuilt(build.stderr[-1500:] if build else "no result")
        p = self.run(self.root / "target" / "release" / "temperd-dst", "soak-timers", seeds, 2000, timeout=2 * LIMIT)
        if p is None:
            return f"no result in {2 * LIMIT} s"
        if not p.returncode:
            return None
        lines = p.stderr.strip().splitlines()
        return next((line for line in lines if line.startswith("seed ") or line.startswith('Error: "seed')), lines[-1] if lines else "failed")[:220]

    def model_based(self, traces):
        failures = []
        for command, paths in traces.items():
            for path in paths:
                p = self.run(self.binary, command, path, timeout=TIME_LIMIT)
                if p is None:
                    failures.append((path.name, f"no result in {TIME_LIMIT} s"))
                elif p.returncode:
                    failures.append((path.name, p.stderr.strip().splitlines()[-1][:220]))
        if not failures:
            return None
        total = sum(len(paths) for paths in traces.values())
        return f"{len(failures)}/{total}: {failures[0][1]}"

    def journals(self, out):
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        cases = [("capture-timer-firing", tc.FIRING), ("capture-timer-entries", tc.ENTRIES)]
        rejected, unreadable, first, total = 0, 0, None, 0
        for command, validator in cases:
            for seed in range(JOURNALS):
                total += 1
                label = f"{command}-{seed}"
                path = out / f"{label}.observations.json"
                self.run(self.binary, command, seed, out / f"{label}.schedule.json", path, timeout=TIME_LIMIT)
                if not path.exists():
                    unreadable += 1
                    continue
                try:
                    facts = json.loads(path.read_text())
                except ValueError as e:
                    unreadable += 1
                    first = first or f"{label}: journal unreadable: {e}"
                    continue
                if first is None:
                    at = validator.smallest_rejected(out / label, facts)
                    if at is not None:
                        rejected += 1
                        first = f"{label}: fact {at}: {facts[at]}"
                elif not validator.accepted(out / label, facts):
                    rejected += 1
        if rejected:
            return f"{rejected}/{total}: {first}"
        if unreadable:
            return f"no fact rejected; {unreadable}/{total} runs left no readable journal: {first or ''}"
        return None

    def storm_and_probes(self):
        """A storm test that fails only at its exact list of probes saw a run change, and the audit
        saw nothing wrong. Any change of behavior can do that, so it is recorded on its own."""
        storm = self.storm()
        if storm and storm.startswith("1:") and "probes never taken" in self.last_output:
            return {"storm": None, "probe_list": storm}
        return {"storm": storm, "probe_list": None}

    def gates(self, traces, out, soak_seeds):
        build = self.run("cargo", "build", "-p", "temperd-dst", "--bins")
        if build is None or build.returncode:
            raise NotBuilt(build.stderr[-1500:] if build else "no result")
        found = {
            "unit": self.unit(),
            "written": self.written(),
            **self.storm_and_probes(),
            "model_based": self.model_based(traces),
            "trace_validation": self.journals(out),
        }
        found["soak"] = self.soak(soak_seeds) if soak_seeds and not found["storm"] else None
        return found


def traces(work):
    out = work / "traces"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    return {
        "drive-timer-firing": generate("timer_firing_mbt", TRACES, 80, timers_seeds.seed("planted firing"), out / "firing"),
        "drive-timer-entries": generate("timer_entries_mbt", TRACES, 80, timers_seeds.seed("planted entries"), out / "entries"),
    }


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--workers", type=int, default=5)
    p.add_argument("--soak", type=int, default=1000)
    p.add_argument("--only", nargs="*")
    p.add_argument("--check-patterns", action="store_true", help="only check that each patch's text still matches, which says nothing about whether it compiles")
    args = p.parse_args()
    args.work = args.work.resolve()
    chosen = [b for b in BUGS if not args.only or b[1] in args.only]
    # Every pattern must match before anything slow starts.
    for _, slug, _, edits in chosen:
        for name, old, _ in edits:
            replace((ROOT / name).read_text(), old, "", f"{slug}: {name}")
    for name, old, _ in HARNESS:
        replace((ROOT / name).read_text(), old, "", name)
    if args.check_patterns:
        print(f"all {len(chosen)} patches match; only a run shows that they compile")
        return
    args.work.mkdir(parents=True, exist_ok=True)
    schedule = traces(args.work)

    free = queue.Queue()
    for i in range(args.workers):
        free.put(Copy(args.work, i))
    lock = threading.Lock()
    results = args.work / "results.jsonl"

    not_built = []

    def record(entry):
        with lock:
            with results.open("a") as f:
                f.write(json.dumps(entry) + "\n")
            print(entry["slug"], {k: v for k, v in entry["found"].items() if v} or "NOTHING NOTICED", flush=True)

    def baseline():
        copy = free.get()
        found = copy.gates(schedule, args.work / "journals-baseline", args.soak)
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
        except NotBuilt as e:
            not_built.append(slug)
            print(f"{slug} NOT MEASURED, it did not build:\n{e}", flush=True)
        finally:
            for name, text in originals.items():
                (copy.root / name).write_text(text)
            free.put(copy)

    baseline()
    with ThreadPoolExecutor(args.workers) as pool:
        list(pool.map(plant, chosen))
    end_run(not_built, len(chosen))


if __name__ == "__main__":
    main()
