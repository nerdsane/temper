#!/usr/bin/env python3
"""Run the actor API's compile tests: each program must fail with the error it expects, or must compile.

Each program in crates/temperd/tests/compile_fail is one binary of a scratch package outside the workspace, so nothing
that must not compile reaches `cargo check --all-targets`. A program passes if the compiler refuses it and one of its
errors has the code and the phrase listed here. The whole message is not compared, because the workspace does not pin a
compiler version and whole messages change at each upgrade.

    python3 scripts/api_compile_tests.py [--show] [--times] [--json FILE]

--show prints each error as the compiler wrote it. --times also measures an actor of realistic size.
"""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
TESTS = ROOT / "crates" / "temperd" / "tests"
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
if not TARGET.is_absolute():
    TARGET = ROOT / TARGET
SCRATCH = TARGET / "api-compile"
JOBS = os.environ.get("API_JOBS", "6")

# program: (error code or None, phrase that must appear in the same error)
FAIL = {
    "fail_send_no_handler": ("E0277", "does not accept `bank::Credit`"),
    "fail_wrong_reply": ("E0271", "Result<Credited, String>"),
    "fail_reply_used_as_wrong_type": ("E0308", "mismatched types"),
    "fail_request_no_response_handler": ("E0277", "Response<bank::Credit>` is not on the `handles(...)` list"),
    "fail_timer_no_handler": ("E0277", "Timer<bank::RetryCredit>` is not on the `handles(...)` list"),
    "fail_handler_not_listed": ("E0277", "does not accept `bank::Credit`"),
    "fail_listed_no_handler": ("E0277", "on its list and no handler"),
    "fail_bad_name": (None, "may hold only a-z, 0-9, - and _"),
    "fail_send_from_handler_not_listed": ("E0277", "does not accept `bank::Credit`"),
    "fail_generic_helper_no_bound": ("E0277", "Response<bank::Credit>` is not on the `handles(...)` list"),
    "fail_response_for_another_message": ("E0277", "Response<bank::Deposit>` is not on the `handles(...)` list"),
    "fail_plain_ctx": ("E0107", "missing generics"),
    "fail_generic_actor": (None, "cannot go on a generic type"),
    "fail_listed_twice": (None, "is on the list twice"),
    "fail_no_list": (None, "needs `handles(...)`"),
    "fail_not_a_message": ("E0277", "cannot be delivered to an actor"),
}
PASS = ["design_example", "request_to_another_type"]

MESSAGES = """
#[derive(Clone, PartialEq, prost::Message)]
pub struct In{i} {{
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(int64, tag = "2")]
    pub amount: i64,
    #[prost(string, repeated, tag = "3")]
    pub notes: Vec<String>,
}}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Out{i} {{
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(int64, tag = "2")]
    pub total: i64,
}}
impl prost::Name for In{i} {{
    const NAME: &'static str = "In{i}";
    const PACKAGE: &'static str = "sized";
}}
impl Message for In{i} {{
    type Reply = Out{i};
}}
"""
HANDLER = """
impl Handler<In{i}> for Big {{
    async fn handle(&mut self, m: In{i}, ctx: &mut Ctx<Self>) -> Result<Out{i}> {{
        self.state.total += m.amount;
        self.state.seen.push(m.id.clone());
        ctx.kv().put("state", &self.state)?;
        let to = ctx.actor::<Big>(&m.id);
        ctx.request(to, &m.id, In{next} {{ id: m.id.clone(), amount: m.amount, notes: m.notes }})?;
        ctx.set_timer(&m.id, ctx.now() + Duration::from_secs(30), Retry {{ id: m.id.clone() }}, 3)?;
        Ok(Out{i} {{ id: m.id, total: self.state.total }})
    }}
}}
impl Handler<Response<In{i}>> for Big {{
    async fn handle(&mut self, response: Response<In{i}>, ctx: &mut Ctx<Self>) -> Result<()> {{
        if response.result.is_ok() {{
            ctx.cancel_timer(&response.label)?;
        }}
        Ok(())
    }}
}}
"""
SIZED = """use std::time::Duration;
use temperd::*;
#[derive(Clone, PartialEq, prost::Message)]
pub struct BigState {{
    #[prost(int64, tag = "1")]
    pub total: i64,
    #[prost(string, repeated, tag = "2")]
    pub seen: Vec<String>,
}}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Retry {{
    #[prost(string, tag = "1")]
    pub id: String,
}}
impl prost::Name for Retry {{
    const NAME: &'static str = "Retry";
    const PACKAGE: &'static str = "sized";
}}
impl Payload for Retry {{}}
{messages}
#[actor(name = "big", state_version = 1, handles({list}, Timer<Retry>))]
pub struct Big {{
    state: BigState,
}}
impl Actor for Big {{
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {{
        Ok(Big {{ state: ctx.kv().get("state")?.unwrap_or_default() }})
    }}
}}
impl Handler<Timer<Retry>> for Big {{
    async fn handle(&mut self, _: Timer<Retry>, _: &mut Ctx<Self>) -> Result<()> {{
        Ok(())
    }}
}}
{handlers}
fn main() {{
    println!("{{}} items", Big::tags().len());
}}
"""


def sized(count):
    messages = "".join(MESSAGES.format(i=i) for i in range(count))
    handlers = "".join(HANDLER.format(i=i, next=(i + 1) % count) for i in range(count))
    items = ", ".join(f"In{i}, Response<In{i}>" for i in range(count))
    return SIZED.format(messages=messages, list=items, handlers=handlers)


def package(sizes):
    """A package outside the workspace, with one binary per program, sharing a lock with the workspace."""
    shutil.rmtree(SCRATCH, ignore_errors=True)
    (SCRATCH / "sized").mkdir(parents=True)
    bins = []
    for name in FAIL:
        bins.append((name, TESTS / "compile_fail" / f"{name}.rs"))
    for name in PASS:
        bins.append((name, TESTS / "compile_pass" / f"{name}.rs"))
    for count in sizes:
        path = SCRATCH / "sized" / f"sized_{count}.rs"
        path.write_text(sized(count))
        bins.append((f"sized_{count}", path))
    manifest = ['[package]', 'name = "api-compile"', 'version = "0.0.0"', 'edition = "2024"', 'publish = false', '',
                '[dependencies]', 'prost = "0.14"', f'temperd = {{ path = "{ROOT}/crates/temperd" }}', '', '[workspace]', '']
    for name, path in bins:
        manifest += ['[[bin]]', f'name = "{name}"', f'path = "{path}"', '']
    (SCRATCH / "Cargo.toml").write_text("\n".join(manifest))
    shutil.copy(ROOT / "Cargo.lock", SCRATCH / "Cargo.lock")


def cargo(args, name, capture_json=True):
    began = time.time()
    command = ["nice", "-n", "10", "cargo", *args, "--bin", name, "--offline", "-j", JOBS]
    if capture_json:
        command += ["--message-format=json-diagnostic-rendered-ansi"]
    env = {**os.environ, "CARGO_TARGET_DIR": str(SCRATCH / "target"), "CARGO_TERM_COLOR": "never"}
    p = subprocess.run(command, cwd=SCRATCH, capture_output=True, text=True, env=env, timeout=1800)
    return p, time.time() - began


def errors_of(stdout):
    found = []
    for line in stdout.splitlines():
        try:
            item = json.loads(line)
        except json.JSONDecodeError:
            continue
        if item.get("reason") != "compiler-message":
            continue
        d = item["message"]
        if d["level"] == "error":
            text = re.sub(r"\x1b\[[0-9;]*m", "", d.get("rendered") or d["message"])
            found.append(dict(code=(d.get("code") or {}).get("code"), message=d["message"], rendered=text))
    return found


def run_fail(a, results):
    bad = 0
    for name, (code, phrase) in FAIL.items():
        p, seconds = cargo(["check"], name)
        errors = errors_of(p.stdout)
        real = [e for e in errors if not e["message"].startswith("aborting") and not e["message"].startswith("could not compile")]
        hit = [e for e in real if (code is None or e["code"] == code) and phrase in e["rendered"]]
        ok = p.returncode != 0 and bool(hit)
        bad += not ok
        results.append(dict(program=name, expected_code=code, expected_phrase=phrase, exit=p.returncode, ok=ok,
                            errors=len(real), first=(hit or real or [dict(message="")])[0]["message"],
                            rendered=(hit or real or [dict(rendered=p.stderr[-800:])])[0]["rendered"]))
        print(f"{'ok  ' if ok else 'FAIL'} {name:40} exit {p.returncode}, {len(real)} error(s), wanted {code or 'macro'}: {phrase}", flush=True)
        if a.show or not ok:
            print((hit or real or [dict(rendered=p.stderr[-800:])])[0]["rendered"], flush=True)
    return bad


def run_pass(results):
    bad = 0
    for name in PASS:
        p, _ = cargo(["check"], name)
        ok = p.returncode == 0
        results.append(dict(program=name, exit=p.returncode, ok=ok))
        print(f"{'ok  ' if ok else 'FAIL'} {name:40} compiles", flush=True)
        if not ok:
            for e in errors_of(p.stdout):
                print(e["rendered"])
            bad += 1
    return bad


def times(sizes, results):
    """Each program once from a built dependency tree, so the numbers are this actor's own cost."""
    for count in sizes:
        name = f"sized_{count}"
        path = SCRATCH / "sized" / f"{name}.rs"
        measured = {}
        for kind, args in (("check", ["check"]), ("build", ["build"])):
            cargo(args, name, capture_json=False)
            samples = []
            for i in range(3):
                # Touching the file makes cargo compile only this program again.
                path.write_text(path.read_text() + f"// {i}\n")
                _, seconds = cargo(args, name, capture_json=False)
                samples.append(round(seconds, 2))
            measured[kind] = samples
        lines = len(path.read_text().splitlines())
        results.append(dict(program=name, items=count * 2 + 1, lines=lines, **measured))
        print(f"{name}: {count * 2 + 1} items, {lines} lines, check {measured['check']} s, build {measured['build']} s", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--show", action="store_true")
    p.add_argument("--times", action="store_true")
    p.add_argument("--json", type=Path)
    a = p.parse_args()
    sizes = [5, 15, 40] if a.times else []
    package(sizes)
    results = []
    failed = run_fail(a, results)
    failed += run_pass(results)
    if a.times:
        times(sizes, results)
    if a.json:
        a.json.write_text(json.dumps(results, indent=1))
    if failed:
        sys.exit(f"{failed} compile tests did not end as expected")
    print(f"{len(FAIL)} must-fail programs refused with the expected error, {len(PASS)} must-compile programs compile")


if __name__ == "__main__":
    main()
