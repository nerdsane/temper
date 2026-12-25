#!/usr/bin/env python3
"""Plant one bug at a time in a scratch copy and record which test type notices.

Each test type runs regardless of the others, so the table shows what each one catches alone,
including what nothing catches. A bug the storms miss also gets a soak, which shows whether
storms cannot reach it or only rarely do. The real-thread test and the opt-out check run only
on the runtime group, since the rest of the bugs do not touch what those two look at, and the
real-thread test's timing does not stand up to five copies building at once. Nothing here
touches the checkout. For trace validation the scratch copy's capture commands run the audit
in record-only mode and keep the journal of a run that stopped.

    python3 scripts/execution_planted_bugs.py --work DIR [--workers 5] [--soak 1000] [--only SLUG ...]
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
import execution_conformance as ec
from planted_bugs import LIMIT, NotBuilt, end_run, must_compile, patch, replace, run_group
from storage_conformance import ROOT, fixed_schedules, generate

CORE = "crates/execution/src/core.rs"
ENGINE = "crates/execution/src/engine.rs"
RUN = "crates/execution/src/run.rs"
OWNER = "crates/ownership/src/actor.rs"
LOCAL = "crates/storage/src/local.rs"
DB = "crates/storage/src/db.rs"
STORAGE = "crates/storage/src/core.rs"
RUNTIME = "crates/runtime/src/lib.rs"
BIN = "crates/dst/src/bin/temperd-dst.rs"

RULES = "Rule removals in Rust"
JOINS = "Engine joins"
ONLY = "Rust only"
THREADS = "Runtime"

# (group, slug, what is wrong, [(file, old, new), ...])
BUGS = [
    (RULES, "commit-on-failure", "A failed handler's changes commit", [
        (CORE, """            RunResult::Err(error) | RunResult::Panicked(error) => {
                run.failed = Some(error);
                self.out.push(Effect::Rollback { work, actor });
            }
""", """            RunResult::Err(_) | RunResult::Panicked(_) => {
                run.returned = Some((vec![], sends));
                self.out.push(Effect::Commit { work, actor, current: None });
            }
"""),
    ]),
    (RULES, "error-skips-gate", "A handler's error leaves without waiting for durability or a check", [
        (CORE, """                s.tickets.insert(
                    ticket,
                    Ticket {
                        message: run.message,
                        paced: None,
                        outcome: Outcome::HandlerError(run.failed.unwrap_or_default()),
                        sends: vec![],
                        notes: vec![],
                        retire: vec![],
                        seq,
                        times: run.times,
                    },
                );
                self.out.push(Effect::Hold {
                    activation: activation.clone(),
                    ticket,
                    message: run.message,
                    seq,
                    retire: vec![],
                });
""", """                let _ = (ticket, seq);
                if let Some(message) = run.message {
                    self.out.push(Effect::Reply {
                        message,
                        outcome: Outcome::HandlerError(run.failed.unwrap_or_default()),
                    });
                }
"""),
    ]),
    (RULES, "evict-with-held", "An actor with held replies counts as idle", [
        (CORE, """            && self.mailbox.is_empty()
            && self.tickets.is_empty()
""", """            && self.mailbox.is_empty()
"""),
    ]),
    (RULES, "evict-with-mailbox", "An actor with waiting messages counts as idle", [
        (CORE, """            && self.mailbox.is_empty()
            && self.tickets.is_empty()
""", """            && self.tickets.is_empty()
"""),
    ]),
    (RULES, "wakeup-past-refused-close", "A refused close still asks for its idle timer", [
        (CORE, """            if s.idle() && s.close_retry_at_ms.is_none() {
                if s.let_go""", """            if s.idle() {
                if s.let_go"""),
    ]),
    (RULES, "wakeup-past-return", "A deadline after the return still asks for a timer", [
        (CORE, """                .filter(|r| {
                    !r.cancelled
                        && (r.holding_entry || (r.returned.is_none() && r.failed.is_none()))
                })
""", """                .filter(|r| !r.cancelled)
"""),
    ]),
    (RULES, "wakeup-past-blocked-reset", "A log reset that cannot run yet still asks for a timer", [
        (ENGINE, """            .filter(|(actor, _)| self.may_reset_log(actor))
""", """            .filter(|_| true)
"""),
    ]),
    (RULES, "gate-reorder", "A batch of replies leaves in reverse order", [
        (CORE, "        for id in tickets {\n", "        for id in tickets.into_iter().rev() {\n"),
    ]),
    (RULES, "join-running-check", "A reply that arrives during a check leaves with that check", [
        (OWNER, """                a.checking = false;
                if batch.len() > 1 {
                    self.hit(P::BatchReleased);
                }
                self.out.push(Effect::Release {
                    check,
""", """                a.checking = false;
                let mut batch = batch;
                while let Some((reply, _)) = a.waiting.pop_front() {
                    batch.push(reply);
                }
                self.out.push(Effect::Release {
                    check,
"""),
    ]),
    (RULES, "keep-failed-sends", "A handler past its limit that returned OK keeps its sends", [
        (CORE, """            RunResult::Ok(_) if run.cancelled => {
                self.reached.hit(Probe::OkPastLimit);
                run.failed = Some("the handler ran past its limit".into());
""", """            RunResult::Ok(_) if run.cancelled => {
                self.reached.hit(Probe::OkPastLimit);
                run.returned = Some((vec![], sends));
                run.failed = Some("the handler ran past its limit".into());
"""),
        (CORE, """                        outcome: Outcome::HandlerError(run.failed.unwrap_or_default()),
                        sends: vec![],
""", """                        outcome: Outcome::HandlerError(run.failed.unwrap_or_default()),
                        sends: run.returned.map(|r| r.1).unwrap_or_default(),
"""),
    ]),
    (RULES, "keep-instance", "A failed handler's actor takes the next message with no rebuild", [
        (CORE, """            RunKind::Message => {
                s.stage = Stage::Rebuilding;
""", """            RunKind::Message => {
"""),
        (CORE, """                    retire: vec![],
                });
                self.finish_part(now_ms, work, Part::Disk);
                self.build(now_ms, &activation);
""", """                    retire: vec![],
                });
                self.finish_part(now_ms, work, Part::Disk);
                self.try_start(now_ms, &activation.actor);
"""),
    ]),
    (RULES, "no-loaded-limit", "A node loads past its limit", [
        (CORE, "if count >= self.config.loaded_limit {", "if false && count >= self.config.loaded_limit {"),
    ]),
    (RULES, "no-loading-limit", "A node loads any number at once", [
        (CORE, "if loading >= self.config.loading_limit {", "if false && loading >= self.config.loading_limit {"),
    ]),
    (RULES, "no-log-limit", "Handlers start however long the log is", [
        (CORE, "self.log_frames >= config.log_limit_frames && !self.log_resettable",
         "false && self.log_frames >= config.log_limit_frames && !self.log_resettable"),
    ]),
    (RULES, "reentrant", "A second handler starts while one runs", [
        (CORE, "if s.stage != Stage::Ready || s.run.is_some() || s.log_full(&config) {",
         "if s.stage != Stage::Ready || s.log_full(&config) {"),
    ]),
    (RULES, "release-before-durable", "A reply's check starts before its file is stored", [
        (OWNER, """        while let Some(&(reply, txid)) = a.waiting.front()
            && txid <= durable
        {
""", """        while let Some(&(reply, _)) = a.waiting.front() {
"""),
    ]),
    (RULES, "reload-over-zombie", "A reload starts beside leftover work", [
        (CORE, """            if !s.in_flight.is_empty() {
                i += 1;
                continue;
            }
""", ""),
    ]),
    (RULES, "route-drops-mailbox", "A routed actor's waiting messages disappear", [
        (CORE, "            self.refuse_mailbox(actor, &RefuseReason::Moved { node, address });\n",
         """            let _ = (node, address);
            if let Some(s) = self.actors.get_mut(actor) {
                s.mailbox.clear();
            }
"""),
    ]),
    (RULES, "send-early", "A handler's sends leave at its commit", [
        (CORE, """                outcome: Outcome::Ok(reply),
                sends,
""", """                outcome: Outcome::Ok(reply),
                sends: vec![],
"""),
        (CORE, """        let ticket = self.next_ticket;
        self.next_ticket += 1;
        s.tickets.insert(
            ticket,
            Ticket {
                message,
""", """        for message in sends {
            self.out.push(Effect::Deliver {
                from: actor.clone(),
                message,
            });
        }
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        s.tickets.insert(
            ticket,
            Ticket {
                message,
"""),
    ]),
    (RULES, "skip-check", "A check passes whatever the owner record says", [
        (OWNER, "Ok(Some((actual, _))) if actual == expected => {", "Ok(Some((actual, _))) if actual == expected || actual != expected => {"),
    ]),
    (RULES, "resend-unknown", "A message that may have run is refused, so its sender sends it again", [
        (CORE, """        for t in tickets.into_values() {
            if let Some(group) = &t.paced {
                self.paces.ended(group);
            }
            if let Some(message) = t.message {
                self.out.push(Effect::Reply {
                    message,
                    outcome: Outcome::Unknown("this node lost the actor".into()),
                });
            }
        }
""", """        for t in tickets.into_values() {
            if let Some(group) = &t.paced {
                self.paces.ended(group);
            }
            if let Some(message) = t.message {
                self.out.push(Effect::Refuse {
                    message,
                    reason: RefuseReason::Fenced,
                });
            }
        }
"""),
    ]),
    (RULES, "send-without-check", "A failed check still lets held sends out", [
        (CORE, """        for t in tickets.into_values() {
            if let Some(group) = &t.paced {
""", """        for t in tickets.into_values() {
            for message in t.sends {
                self.out.push(Effect::Deliver {
                    from: actor.to_owned(),
                    message,
                });
            }
            if let Some(group) = &t.paced {
"""),
    ]),
    (JOINS, "wrong-ticket", "The engine gives Node the wrong ticket number", [
        (ENGINE, "                    reply: ticket,\n", "                    reply: ticket + 1,\n"),
    ]),
    (JOINS, "dropped-unload", "The engine does not tell Execution about an Unload", [
        (ENGINE, """            OwnerEffect::Unload { actor, reason } => Some(Event::Unload {
                actor: actor.clone(),
                reason: reason.clone(),
            }),
""", """            OwnerEffect::Unload { .. } => None,
"""),
    ]),
    (JOINS, "stale-seq", "A held reply waits for the commit before its own", [
        (ENGINE, """                    reply: ticket,
                    seq,
""", """                    reply: ticket,
                    seq: seq.saturating_sub(1),
"""),
    ]),
    (JOINS, "two-captures", "A second capture starts while one is in flight", [
        (ENGINE, """            if self.capturer.contains_key(&actor)
                || self.closes.contains_key(&actor)
""", """            if self.closes.contains_key(&actor)
"""),
    ]),
    (ONLY, "no-catch-panic", "A handler's panic is not caught", [
        (RUN, "match catch_unwind(AssertUnwindSafe(|| future.poll(cx))) {",
         "match Ok::<_, Box<dyn Any + Send>>(AssertUnwindSafe(|| future.poll(cx))()) {"),
        (RUN, "    panic::{AssertUnwindSafe, catch_unwind},\n", "    panic::AssertUnwindSafe,\n"),
    ]),
    (ONLY, "cancel-keeps-running", "A handler past its limit is not cancelled", [
        (CORE, """            run.cancelled = true;
            self.reached.hit(Probe::DeadlinePassed);
            let work = run.work;
            self.out.push(Effect::Cancel { work });
""", """            run.cancelled = true;
            self.reached.hit(Probe::DeadlinePassed);
"""),
    ]),
    (ONLY, "reload-beside-tracked-work", "The engine's own disk work does not hold a reload back", [
        (CORE, """            .or_insert_with(|| Slot::new(0))
            .in_flight
            .insert((work, Part::Task));
        work
""", """            .or_insert_with(|| Slot::new(0));
        work
"""),
    ]),
    (ONLY, "waiters-front-only", "Only the actor at the front of the queue counts as waiting for room", [
        (CORE, """                self.start_room_waits(now_ms);
""", """                if s.room_since_ms.is_none() {
                    s.room_since_ms = Some(now_ms);
                    self.room_waiting += 1;
                }
"""),
    ]),
    (ONLY, "stale-committed", "A commit from before a fence finishes whichever handler runs now", [
        (CORE, """            .run
            .as_ref()
            .is_some_and(|r| r.work == work)
            .then(|| actor.clone())
""", """            .run
            .as_ref()
            .is_some()
            .then(|| actor.clone())
"""),
    ]),
    (ONLY, "write-in-activate", "An activation hook can write", [
        (DB, """            read_only: true,
            observing: false,
""", """            read_only: false,
            observing: false,
"""),
    ]),
    (ONLY, "ctx-after-fence", "A handler's Ctx still works after its actor left", [
        (LOCAL, """        if self.is_closed() {
            return Err("this actor has left the node".into());
        }
        let mut writer = self.writer()?;
        if read_only {
""", """        let mut writer = self.writer()?;
        if read_only {
"""),
    ]),
    (THREADS, "commit-on-core", "A commit runs on the core thread", [
        (RUNTIME, """                self.commit.run(move || {
                    let done = match run::save(&slot, current.as_ref()) {
                        Ok(saved) => Done::Committed {
                            work,
                            seq: saved.seq,
                            log_frames: saved.log_frames,
                            pages: saved.pages,
                        },
                        Err(error) => Done::CommitFailed { work, error },
                    };
                    Self::report(&to_core, done);
                });
""", """                let done = match run::save(&slot, current.as_ref()) {
                    Ok(saved) => Done::Committed {
                        work,
                        seq: saved.seq,
                        log_frames: saved.log_frames,
                        pages: saved.pages,
                    },
                    Err(error) => Done::CommitFailed { work, error },
                };
                Self::report(&to_core, done);
"""),
    ]),
    (THREADS, "pass-holds-writer", "The capturer holds the writer lock while it builds a file", [
        (LOCAL, """        Ok(locked(&self.capturer)?
            .pass(txid, snapshot, timestamp_ms)?
""", """        let mut capturer = locked(&self.capturer)?;
        let _writer = self.writer()?;
        Ok(capturer
            .pass(txid, snapshot, timestamp_ms)?
"""),
    ]),
    (THREADS, "acquire-parses-locked", "The capturer parses the whole log under the writer lock", [
        (LOCAL, """            let log = capturer.begin_read()?;
""", """            let log = capturer.begin_read()?;
            capturer.note_log(&log);
"""),
        (LOCAL, """        };
        capturer.note_log(&log);
""", """        };
"""),
    ]),
    (THREADS, "spawn-outside", "A task starts outside spawn.rs", [
        (RUNTIME, """    fn files(&self) -> Handle {
""", """    fn files(&self) -> Handle {
        drop(self.files.as_ref().expect("the node is running").handle().spawn(async {}));
"""),
    ]),
    (THREADS, "opt-out-outside", "An opt-out appears outside spawn.rs", [
        (RUNTIME, """    fn files(&self) -> Handle {
""", """    #[expect(nondeterministic_task_spawn, reason = "a shortcut")]
    fn files(&self) -> Handle {
        drop(self.files.as_ref().expect("the node is running").handle().spawn(async {}));
"""),
    ]),
    (THREADS, "fixed-request-limit", "A large file gets the same 2 s as a small request", [
        (STORAGE, "    base_ms.saturating_add(bytes / SLOWEST_BYTES_PER_MS)\n",
         "    let _ = bytes / SLOWEST_BYTES_PER_MS;\n    base_ms\n"),
    ]),
    (THREADS, "no-queue-limit", "Any number of messages may wait for the core thread", [
        (RUNTIME, """    pub fn send(&self, message: Message) {
        if self.queued.fetch_add(1, Ordering::Relaxed) >= QUEUED_MESSAGE_LIMIT {""",
         """    pub fn send(&self, message: Message) {
        if self.queued.fetch_add(1, Ordering::Relaxed) >= u64::MAX {"""),
    ]),
    (THREADS, "starved-timers", "A steady stream of results keeps timers from running", [
        (RUNTIME, """            if brain.next_wakeup_ms(now) == Some(0) {
                step(&mut brain, &mut executor, Routed::Engine(Input::Timer));
            }
""", ""),
    ]),
]

# The scratch copy's captures keep going past what the audit sees, and keep the journal.
HARNESS = [
    (BIN, "    c.audit.record_only = fault.is_some();\n    c.record_execution_observations()?;\n",
     "    let _ = fault.is_some();\n    c.audit.record_only = true;\n    c.record_execution_observations()?;\n"),
    (BIN, "        &c.execution_observations().ok_or(\"no journal\")?,\n    )?;\n    run\n}\n",
     "        &c.execution_observations().ok_or(\"no journal\")?,\n    )?;\n    println!(\"{run:?}\");\n    Ok(())\n}\n"),
]

JOURNALS = 12
TIME_LIMIT = 300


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
        p = self.run("cargo", "test", "--no-fail-fast", *selection, "--", "--test-threads=1")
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

    def written(self):
        return self.cargo_test(
            "-p", "temperd-execution", "-p", "temperd-storage", "-p", "temperd-ownership", "-p", "temperd-dst",
            "--lib", "--test", "core", "--test", "actor_db", "--test", "storage", "--test", "ownership", "--test", "execution",
        )

    def storm(self):
        return self.cargo_test("-p", "temperd-dst", "--test", "execution_storm")

    def soak(self, seeds):
        # In release, because a debug soak of this size takes most of an hour.
        build = self.run("cargo", "build", "--release", "-p", "temperd-dst", "--bins")
        if build is None or build.returncode:
            raise NotBuilt(build.stderr[-1500:] if build else "no result")
        release = self.root / "target" / "release" / "temperd-dst"
        p = self.run(release, "soak-execution", seeds, 1000, timeout=2 * LIMIT)
        if p is None:
            return f"no result in {2 * LIMIT} s"
        if not p.returncode:
            return None
        # A test actor's panics print here too, so the failure is the line that names its seed.
        lines = p.stderr.strip().splitlines()
        return next((line for line in lines if line.startswith("Error: \"seed") or line.startswith("seed ")), lines[-1] if lines else "failed")[:220]

    def model_based(self, traces):
        failures = []
        for path in traces:
            p = self.run(self.binary, "drive-execution", path, timeout=TIME_LIMIT)
            if p is None:
                failures.append((path.name, f"no result in {TIME_LIMIT} s"))
            elif p.returncode:
                failures.append((path.name, p.stderr.strip().splitlines()[-1][:220]))
        if not failures:
            return None
        return f"{len(failures)}/{len(traces)}: {failures[0][1]}"

    def journals(self, out):
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        cases = [
            ("capture-execution", lambda d: ec.parse_events(d, ec.MODEL_BOUNDS, (99,)), ec.model_facts, ec.MODEL),
            ("capture-execution-flow", lambda d: ec.parse_events(d, ec.FLOW_BOUNDS), ec.flow_facts, ec.FLOW),
        ]
        rejected, unreadable, first, total = 0, 0, None, 0
        for command, parse, to_facts, validator in cases:
            for seed in range(JOURNALS):
                total += 1
                label = f"{command}-{seed}"
                path = out / f"{label}.observations.json"
                self.run(self.binary, command, seed, out / f"{label}.schedule.json", path, timeout=TIME_LIMIT)
                if not path.exists():
                    unreadable += 1
                    continue
                try:
                    facts = to_facts(parse(json.loads(path.read_text())))
                except (ec.Failure, ValueError) as e:
                    unreadable += 1
                    first = first or f"{label}: journal unreadable: {e}"
                    continue
                # The first rejection is worth locating. After that, only the count matters.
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

    def real_threads(self):
        return self.cargo_test("-p", "temperd-runtime", "--test", "real_threads", "--profile", "timed")

    def opt_outs(self):
        p = self.run("bash", "scripts/check_opt_outs.sh")
        if p is None:
            return f"no result in {LIMIT} s"
        return None if not p.returncode else (p.stdout + p.stderr).strip().splitlines()[-1][:220]

    def linter(self):
        p = self.run("cargo", "determinism", "check", "-p", "temperd-runtime", "--all-targets")
        if p is None:
            return f"no result in {LIMIT} s"
        if not p.returncode:
            return None
        # A finding of the linter's own also ends in "could not compile".
        if "nondeterministic" not in p.stderr:
            must_compile(p)
        return next((line for line in p.stderr.splitlines() if line.startswith("error")), "failed")[:220]

    def storm_and_probes(self):
        """A storm test that fails only at its exact list of probes saw a run change, and the audit
        saw nothing wrong. Any change of behavior can do that, so it is recorded on its own."""
        storm = self.storm()
        if storm and storm.startswith("1:") and "probes never taken" in self.last_output:
            return {"storm": None, "probe_list": storm}
        return {"storm": storm, "probe_list": None}

    def gates(self, traces, out, soak_seeds, group):
        build = self.run("cargo", "build", "-p", "temperd-dst", "--bins")
        if build is None or build.returncode:
            raise NotBuilt(build.stderr[-1500:] if build else "no result")
        found = {
            "written": self.written(),
            **self.storm_and_probes(),
            "model_based": self.model_based(traces),
            "trace_validation": self.journals(out),
        }
        found["soak"] = self.soak(soak_seeds) if soak_seeds and not found["storm"] else None
        if group in (None, THREADS):
            found["real_thread"] = self.real_threads()
            found["opt_outs"] = self.opt_outs()
            found["linter"] = self.linter()
        return found


def traces(work):
    out = work / "traces"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    return [*generate("execution_mbt", 30, 80, 47, out / "execution_mbt"), *fixed_schedules("execution_mbt_scenarios", out)]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--workers", type=int, default=5)
    p.add_argument("--soak", type=int, default=1000)
    p.add_argument("--only", nargs="*")
    p.add_argument("--check-patterns", action="store_true", help="only check that each patch's text still matches, which says nothing about whether it compiles")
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
    if args.check_patterns:
        print(f"all {len(chosen)} patches match; only a run shows that they compile")
        return
    schedule = traces(args.work)
    print("traces:", len(schedule), flush=True)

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
        found = copy.gates(schedule, args.work / "journals-baseline", args.soak, None)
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
            found = copy.gates(schedule, args.work / f"journals-{slug}", args.soak, group)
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
        for future in [pool.submit(plant, bug) for bug in chosen]:
            future.result()
    end_run(not_built, len(chosen))


if __name__ == "__main__":
    main()
