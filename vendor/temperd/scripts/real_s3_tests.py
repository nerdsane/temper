#!/usr/bin/env python3
"""Run what should run against a real S3 bucket, under one prefix, and write one summary.

    eval "$(aws configure export-credentials --format env)"
    python3 scripts/real_s3_tests.py --bucket NAME --region REGION --prefix SOME/PREFIX

THE REAL RUN HAS NEVER HAPPENED. Nobody working on this has had a bucket or credentials. This script has run against
LocalStack only, which imitates S3, does not check signatures and is not evidence about AWS. Treat the first real run as a
test of this script too.

What it touches. Everything goes under `<prefix>/run-<time>-<random>/`, which it checks is empty first and removes at the end.
It never deletes outside that, and it refuses to run with no prefix. `--keep` leaves the run's objects there.

How. `real_s3.rs` hard-codes its keys, and the stack's tests write at the bucket's root, so neither can be told a prefix.
They talk instead to a proxy this script runs on 127.0.0.1, with dummy credentials. It adds the run's prefix to every key, signs
each request itself and refuses any request it doesn't recognise, such as a copy or a multi-object delete. So those test
binaries never hold a real credential. Only `direct`'s tests do, and they write only under the prefix they were built with.

    direct      crates/s3/tests/real_s3_contract.rs. contract.rs's scripts, compared with the simulated bucket, with no proxy.
                The only group that runs the SDK's own signing, TLS and region against the bucket.
    contract    crates/s3/tests/real_s3.rs as written, then twice through a proxy that sabotages it, as
                scripts/localstack_tests.py does. Each sabotaged run must fail at the check it attacks.
    stack       crates/runtime/tests/localstack.rs. Ownership, storage, execution, timers and messaging on the bucket.
    size        The part of crates/runtime/tests/localstack_size.rs that asks a question of S3.

    --include big          Objects and actors of 128 and 240 MiB. Costs transfer, memory and time.
    --include paced-load   One paced load with a node killed. Thousands of requests.
    --include bank         apps/bank-actor end to end, with --bank-transfers transfers.

`--list` prints all of that and every test left out with its reason (cost, injected faults, or an answer that wouldn't come from
S3), with no network and no credentials. A test in a file that nobody has classified isn't run, and fails the run.

Set up first. Use a scratch bucket with no versioning: on a versioned one each delete leaves a marker and the old versions, and
the clean-up here won't see them. Add an expiry rule on the prefix as a backstop. The credentials need s3:GetObject,
s3:PutObject and s3:DeleteObject under the prefix, and s3:ListBucket on the bucket. Without s3:ListBucket, S3 answers a read of a
missing key with 403 rather than 404, and the tests read that as a failure. Credentials come from AWS_ACCESS_KEY_ID,
AWS_SECRET_ACCESS_KEY and, if it's set, AWS_SESSION_TOKEN.

`--endpoint URL` sends everything to that server instead of s3.<region>.amazonaws.com, and takes `test`/`test` if no credentials
are set. `--self-check` checks the signing against AWS's published examples, which every run also does first.

Times through the proxy aren't S3's: each request goes through Python and a new TLS connection. So a failure here that depends on
timing needs reading before it counts against the product. The proxy never retries, as `Bucket` never does.

Runs at nice 19 and four build jobs, each test in a process of its own, one at a time.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone
import hashlib
import hmac
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import re
import secrets
import signal
import subprocess
import sys
import threading
import time
from types import SimpleNamespace
from urllib.parse import parse_qsl, quote, unquote, urlsplit
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True
from localstack_tests import ROOT, base_env, build, listed, result_of, sabotage_proxy  # noqa: E402

EST = timezone(timedelta(hours=-5), "EST")
CONTRACT_TEST = "conditional_writes_checksums_and_listing_behave_as_the_store_contract_says"
LOCAL_BUCKET = "temperd-contract"
# As scripts/localstack_tests.py attacks it: what's taken off every request, and what the test must then say.
ATTACKS = {
    "without conditions": ({b"if-match", b"if-none-match"}, "left: Stored"),
    "without checksums": ({b"x-amz-checksum-sha256"},
                          "assertion failed: matches!(s3.execute(&bad).await, Response::Failed(_))"),
}
# List prices for S3 Standard in us-east-1, per 1,000 requests, as I remember them. Not checked against AWS.
PRICE_PER_1000 = {"PUT": 0.005, "LIST": 0.005, "GET": 0.0004, "DELETE": 0.0}

STACK = """ownership_a_claim_stores_the_owner_record_and_the_lease ownership_the_lease_renews_on_the_store
ownership_control_a_held_renewal_stops_the_node ownership_a_second_node_is_routed_then_takes_over_a_dead_owner
ownership_a_replaced_owner_gets_no_ok_for_a_later_write ownership_a_stale_owners_reply_is_blocked_and_its_late_upload_changes_nothing
storage_a_reply_waits_for_its_upload_and_the_file_decodes storage_restore_on_another_node_with_a_snapshot_before_the_first_reply
storage_restore_after_a_kill_keeps_every_answered_write storage_control_a_damaged_file_is_not_restored
execution_failures_roll_back_in_the_bucket_too execution_eviction_stores_a_final_snapshot_and_a_reload_reuses_the_file
timers_a_loaded_actors_timer_fires_and_its_entry_is_retired timers_control_a_held_entry_holds_the_reply
timers_a_restart_wakes_the_actor_by_scanning_the_bucket timers_control_with_no_scanner_the_timer_does_not_fire
timers_a_scanner_is_elected_and_replaced messaging_a_send_crosses_two_nodes_over_mutual_tls messaging_a_moved_actor_is_followed
messaging_a_refusal_ends_a_send_and_a_budget_retries_it messaging_a_timer_set_before_a_handoff_fires_across_nodes""".split()
SIZE = """listing_pages_at_one_thousand_in_key_order listing_order_is_by_bytes_for_keys_the_system_makes
etags_are_the_same_quoted_string_from_a_write_and_a_read checksums_refuse_wrong_bytes_and_store_nothing
a_swap_on_a_missing_key_is_reported racing_conditional_writes_have_one_winner
control_racing_writes_with_no_conditions_have_many_winners awkward_actor_names_survive_a_restore_and_a_timer
an_actor_name_past_the_key_limit_is_reported a_restore_reads_past_the_first_page_of_files
control_a_gap_past_the_first_page_stops_the_restore_there a_scan_reads_past_the_first_page_of_wake_entries
control_with_no_409_the_timer_has_its_entry_and_fires""".split()
BIG = """a_128_mib_object_goes_up_and_comes_back a_240_mib_object_goes_up_and_comes_back
a_128_mib_actor_commits_and_restores_through_the_stack a_240_mib_actor_commits_and_restores_through_the_stack""".split()
PACED = ["a_paced_load_with_a_node_killed_loses_no_lease_on_a_survivor"]

FAULT = "Injected fault: pauses or unplugs the LocalStack container with docker, and nobody can pause S3."
CONTROL = "Only means something beside the fault tests in its file, which can't run here."
LOCAL = "Injected fault: the failure comes from the test's local proxy, so S3's own behaviour isn't what's being tested."
LOAD = ("Cost: sends messages as fast as it can for minutes, up to millions of them, and a proxy in Python makes the rate "
        "meaningless. Run a load from a machine in the bucket's region, with no proxy, on purpose.")
UNSUITED = {
    "localstack_faults": {name: FAULT for name in """a_short_pause_leaves_the_node_serving_and_loses_nothing
a_long_pause_stops_the_node_and_a_restart_loses_nothing a_short_connection_loss_leaves_the_node_serving_and_loses_nothing
a_long_connection_loss_stops_the_node_and_a_restart_loses_nothing claims_caught_in_a_short_pause_leave_no_actor_stuck
a_node_cut_off_from_the_store_loses_its_actors_to_one_that_is_not direct_a_long_pause_stops_the_node_and_a_restart_loses_nothing
direct_a_long_connection_loss_stops_the_node_and_a_restart_loses_nothing repeated_pauses_shorter_than_the_lease_leave_the_node_serving
a_long_pause_stops_the_whole_cluster_and_both_nodes_restart""".split()} | {
        "control_with_no_fault_the_same_run_answers_and_does_not_stop": CONTROL,
        "control_the_loss_check_sees_a_file_taken_from_the_bucket": CONTROL,
    },
    "localstack_size": {
        "errors_map_to_responses_with_one_attempt_each": LOCAL,
        "an_upload_survives_a_slow_down": LOCAL,
        "an_upload_survives_an_internal_error": LOCAL,
        "an_upload_survives_a_conditional_request_conflict": LOCAL,
        "a_renewal_survives_a_conditional_request_conflict": LOCAL,
        "a_claim_survives_a_conditional_request_conflict": LOCAL,
        "a_409_on_a_handoff_is_reported": LOCAL,
        "a_409_on_a_timer_entry_lands_on_the_retry_and_the_timer_fires_after_a_restart": LOCAL,
        "a_409_that_does_not_end_fails_the_run_at_the_entry_limit": LOCAL,
        "localstack_wedges_reads_after_a_refused_overwrite": "Ignored: a LocalStack defect, nothing to do with S3.",
        "a_missing_bucket_is_a_failure_and_never_missing_or_empty":
            "The answer wouldn't come from S3: the proxy turns every bucket name into a folder under the run's prefix.",
    },
    "localstack_load": {
        "real_load_at_full_rate_with_a_node_killed_keeps_each_start_and_each_answer": LOAD,
        "real_load_at_full_rate_with_no_kill_keeps_each_start_and_each_answer": LOAD,
        "real_load_as_a_flood_with_a_node_killed_keeps_each_start_and_each_answer": LOAD,
        "control_a_message_sent_twice_shows_in_the_starts_and_the_table": "Cost: the load's own control, a load run. It tests the load's check, not S3.",
        "control_a_held_renewal_shows_as_a_lost_lease_with_a_healthy_canary": "Cost and injected fault: a load run with a renewal held at the local proxy.",
    },
    "localstack": {},
}
OPTIONS = {"big": BIG, "paced-load": PACED}
FILE_OF_OPTION = {"big": "localstack_size", "paced-load": "localstack_load"}


def now():
    return datetime.now(EST)


def clock(moment=None):
    return (moment or now()).strftime("%Y-%m-%d %H:%M:%S EST")


# ---- Signing ----


def query_string(pairs):
    encoded = sorted((quote(k, safe="-_.~"), quote(v, safe="-_.~")) for k, v in pairs)
    return "&".join(f"{k}={v}" for k, v in encoded)


def authorization(method, path, query, headers, payload_hash, key, secret, region, amz_date):
    """Signature Version 4 over every header in `headers`."""
    lower = {k.lower(): " ".join(str(v).split()) for k, v in headers.items()}
    names = sorted(lower)
    signed = ";".join(names)
    canonical = "\n".join([method, path, query, "".join(f"{n}:{lower[n]}\n" for n in names), signed, payload_hash])
    scope = f"{amz_date[:8]}/{region}/s3/aws4_request"
    to_sign = "\n".join(["AWS4-HMAC-SHA256", amz_date, scope, hashlib.sha256(canonical.encode()).hexdigest()])
    derived = ("AWS4" + secret).encode()
    for part in (amz_date[:8], region, "s3", "aws4_request"):
        derived = hmac.new(derived, part.encode(), hashlib.sha256).digest()
    signature = hmac.new(derived, to_sign.encode(), hashlib.sha256).hexdigest()
    return f"AWS4-HMAC-SHA256 Credential={key}/{scope},SignedHeaders={signed},Signature={signature}"


def self_check():
    """The four examples in AWS's "Signature Calculations for the Authorization Header" for S3."""
    key, secret = "AKIAIOSFODNN7EXAMPLE", "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"
    empty = hashlib.sha256(b"").hexdigest()
    date = "20130524T000000Z"
    host = "examplebucket.s3.amazonaws.com"
    put_hash = hashlib.sha256(b"Welcome to Amazon S3.").hexdigest()
    examples = [
        ("GET", "/test.txt", [], {"host": host, "range": "bytes=0-9", "x-amz-content-sha256": empty, "x-amz-date": date}, empty,
         "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"),
        ("PUT", "/test%24file.text", [], {"date": "Fri, 24 May 2013 00:00:00 GMT", "host": host, "x-amz-content-sha256": put_hash,
                                          "x-amz-date": date, "x-amz-storage-class": "REDUCED_REDUNDANCY"}, put_hash,
         "98ad721746da40c64f1a55b78f14c238d841ea1380cd77a1b5971af0ece108bd"),
        ("GET", "/", [("lifecycle", "")], {"host": host, "x-amz-content-sha256": empty, "x-amz-date": date}, empty,
         "fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543"),
        ("GET", "/", [("max-keys", "2"), ("prefix", "J")], {"host": host, "x-amz-content-sha256": empty, "x-amz-date": date}, empty,
         "34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7"),
    ]
    for method, path, pairs, headers, payload, expected in examples:
        made = authorization(method, path, query_string(pairs), headers, payload, key, secret, "us-east-1", date)
        if not made.endswith("Signature=" + expected):
            sys.exit(f"the signing doesn't match AWS's example for {method} {path}: {made}")


# ---- The bucket, through this script's own requests ----


class Upstream:
    """One bucket, reached with a new connection per request and no retries."""

    def __init__(self, base, bucket, region, key, secret, token):
        parts = urlsplit(base)
        self.https = parts.scheme == "https"
        self.host = parts.netloc
        self.bucket, self.region, self.key, self.secret, self.token = bucket, region, key, secret, token

    def request(self, method, object_key, pairs=(), headers=None, body=b""):
        path = "/" + self.bucket + ("/" + quote(object_key, safe="/-_.~") if object_key is not None else "")
        query = query_string(pairs)
        payload = hashlib.sha256(body).hexdigest()
        amz_date = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
        sent = {"host": self.host, "x-amz-date": amz_date, "x-amz-content-sha256": payload, **(headers or {})}
        if self.token:
            sent["x-amz-security-token"] = self.token
        sent["Authorization"] = authorization(method, path, query, sent, payload, self.key, self.secret, self.region, amz_date)
        kind = http.client.HTTPSConnection if self.https else http.client.HTTPConnection
        connection = kind(self.host, timeout=600)
        try:
            connection.request(method, path + ("?" + query if query else ""), body=body, headers=sent)
            answer = connection.getresponse()
            return answer.status, answer.getheaders(), answer.read()
        finally:
            connection.close()

    def list_page(self, prefix, token=None):
        pairs = [("list-type", "2"), ("prefix", prefix)] + ([("continuation-token", token)] if token else [])
        status, headers, body = self.request("GET", None, pairs)
        if status != 200:
            return status, headers, body, [], None
        root = ET.fromstring(body)
        ns = {"s3": root.tag.split("}")[0].strip("{")} if root.tag.startswith("{") else None
        tag = "s3:" if ns else ""
        keys = [c.findtext(f"{tag}Key", namespaces=ns) for c in root.findall(f"{tag}Contents", ns)]
        return status, headers, body, keys, root.findtext(f"{tag}NextContinuationToken", namespaces=ns)

    def keys_under(self, prefix):
        keys, token = [], None
        while True:
            status, _, body, page, token = self.list_page(prefix, token)
            if status != 200:
                raise RuntimeError(f"listing {prefix} answered {status}: {body[:300]!r}")
            keys += page
            if not token:
                return keys


def preflight(upstream, run_prefix):
    """The bucket answers, and this run's prefix holds nothing."""
    try:
        status, headers, body, keys, _ = upstream.list_page(run_prefix + "/")
    except OSError as e:
        sys.exit(f"could not reach {upstream.host}: {e}")
    if status == 301:
        found = dict((k.lower(), v) for k, v in headers).get("x-amz-bucket-region", "another region")
        sys.exit(f"{upstream.bucket} is in {found}, not {upstream.region}. Pass --region {found}.")
    if status in (401, 403):
        sys.exit(f"the credentials can't list {upstream.bucket}: {status}. {body[:300]!r}")
    if status == 404:
        sys.exit(f"{upstream.bucket} doesn't exist: {body[:300]!r}")
    if status != 200:
        sys.exit(f"listing {upstream.bucket} answered {status}: {body[:300]!r}")
    if keys:
        sys.exit(f"{run_prefix}/ already holds {keys[0]}, and a run takes a fresh prefix. Nothing was changed.")


def clean_up(upstream, run_prefix):
    """Delete this run's objects, and only those. Returns (deleted, left, what went wrong)."""
    under = run_prefix + "/"
    try:
        keys = upstream.keys_under(under)
    except (OSError, RuntimeError) as e:
        return 0, None, f"couldn't list what's left: {e}"
    for key in keys:
        # The listing asked for this prefix. A key that isn't under it is a reason to stop deleting anything.
        if not key.startswith(under):
            return 0, None, f"a listing of {under} returned {key}. Deleted nothing."

    def delete(key):
        status, _, body = upstream.request("DELETE", key)
        if status not in (200, 204):
            raise RuntimeError(f"DELETE {key} answered {status}: {body[:200]!r}")

    problem = None
    try:
        with ThreadPoolExecutor(8) as pool:
            list(pool.map(delete, keys))
        left = upstream.keys_under(under)
    except (OSError, RuntimeError) as e:
        problem, left = str(e), None
    return len(keys), left, problem


# ---- The proxy ----


class Proxy(ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 256

    def __init__(self, port, upstream, run_prefix, max_requests, log_path):
        super().__init__(("127.0.0.1", port), Handler)
        self.upstream, self.run_prefix, self.max_requests = upstream, run_prefix, max_requests
        self.lock = threading.Lock()
        self.counts = {"GET": 0, "PUT": 0, "LIST": 0, "DELETE": 0, "refused": 0, "capped": 0, "unreachable": 0}
        self.bytes_in = self.bytes_out = 0
        self.log = open(log_path, "w")

    def handle_error(self, request, client_address):
        # A test that's killed or finished leaves its answer nowhere to go, which is no one's failure.
        if not isinstance(sys.exc_info()[1], ConnectionError):
            super().handle_error(request, client_address)

    def total(self):
        with self.lock:
            return sum(self.counts[k] for k in PRICE_PER_1000)


OBJECT_QUERY = {"x-id"}
LIST_QUERY = {"x-id", "list-type", "prefix", "continuation-token", "start-after", "max-keys", "encoding-type", "fetch-owner"}
FORWARDED = {"content-type", "content-md5", "if-match", "if-none-match", "range", "x-amz-sdk-checksum-algorithm", "x-amz-checksum-mode"}
DROPPED_ANSWER = {"connection", "transfer-encoding", "content-length", "keep-alive", "server", "date"}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    disable_nagle_algorithm = True

    def log_message(self, *_):
        pass

    def answer(self, status, headers, body):
        self.send_response_only(status)
        for name, value in headers:
            self.send_header(name, value)
        if status not in (204, 304):
            self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if body and self.command != "HEAD" and status not in (204, 304):
            self.wfile.write(body)

    def local(self, status, code, message):
        xml = f"<?xml version=\"1.0\"?><Error><Code>{code}</Code><Message>{message}</Message></Error>".encode()
        self.answer(status, [("Content-Type", "application/xml")], xml)

    def refuse(self, why):
        proxy = self.server
        with proxy.lock:
            proxy.counts["refused"] += 1
            proxy.log.write(f"REFUSED {self.command} {self.path}: {why}\n")
        self.local(501, "NotImplemented", "real_s3_tests.py refuses this request: " + why)

    def route(self):
        proxy = self.server
        length = int(self.headers.get("content-length") or 0)
        if "chunked" in (self.headers.get("transfer-encoding") or "").lower():
            self.close_connection = True
            return self.local(411, "MissingContentLength", "send a Content-Length")
        body = self.rfile.read(length) if length else b""

        parts = urlsplit(self.path)
        local_bucket, _, key = unquote(parts.path).lstrip("/").partition("/")
        pairs = parse_qsl(parts.query, keep_blank_values=True)
        names = {name for name, _ in pairs}
        if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*", local_bucket) or set(local_bucket) == {"."}:
            return self.refuse("a path with no bucket name in it")
        if any(segment in (".", "..") for segment in key.split("/")):
            return self.refuse("a key with a dot segment")
        if any(name.lower().startswith("x-amz-copy-source") for name in self.headers):
            return self.refuse("a copy, which could read from outside the prefix")

        under = f"{proxy.run_prefix}/{local_bucket}/"
        if not key:
            if self.command == "PUT":
                # Each test's own bucket is a folder here, so there's nothing to create.
                return self.answer(200, [("Location", "/" + local_bucket)], b"")
            if self.command != "GET" or dict(pairs).get("list-type") != "2" or not names <= LIST_QUERY:
                return self.refuse("a bucket operation other than a version 2 listing")
            sent = dict(pairs)
            sent["prefix"] = under + sent.get("prefix", "")
            if "start-after" in sent:
                sent["start-after"] = under + sent["start-after"]
            return self.forward("LIST", None, list(sent.items()), {}, b"", local_bucket, under)
        if self.command not in ("GET", "HEAD", "PUT", "DELETE") or not names <= OBJECT_QUERY:
            return self.refuse("an operation other than a plain read, write or delete of one object")
        headers = {name.lower(): value for name, value in self.headers.items()
                   if name.lower() in FORWARDED or name.lower().startswith("x-amz-checksum-")}
        kind = {"HEAD": "GET"}.get(self.command, self.command)
        return self.forward(kind, under + key, pairs, headers, body, local_bucket, under)

    def forward(self, kind, full_key, pairs, headers, body, local_bucket, under):
        proxy = self.server
        if full_key is not None and not full_key.startswith(proxy.run_prefix + "/"):
            raise AssertionError(f"{full_key} is outside the run's prefix")
        with proxy.lock:
            spent = sum(proxy.counts[k] for k in PRICE_PER_1000)
            capped = spent >= proxy.max_requests
            proxy.counts["capped" if capped else kind] += 1
            proxy.bytes_in += len(body)
        if capped:
            return self.local(503, "SlowDown", "real_s3_tests.py reached --max-requests, so this never left")
        try:
            status, answered, reply = proxy.upstream.request(self.command, full_key, pairs, headers, body)
        except OSError as e:
            with proxy.lock:
                proxy.counts["unreachable"] += 1
                proxy.log.write(f"UNREACHABLE {self.command} {full_key}: {e}\n")
            return self.local(502, "BadGateway", "the bucket could not be reached")
        if kind == "LIST" and status == 200:
            for tag in (b"Key", b"Prefix", b"StartAfter"):
                reply = reply.replace(b"<" + tag + b">" + under.encode(), b"<" + tag + b">")
            reply = reply.replace(f"<Name>{proxy.upstream.bucket}</Name>".encode(), f"<Name>{local_bucket}</Name>".encode())
        with proxy.lock:
            proxy.bytes_out += len(reply)
            proxy.log.write(f"{status} {self.command} {full_key if full_key else dict(pairs).get('prefix')}\n")
        kept = [(k, v) for k, v in answered if k.lower() not in DROPPED_ANSWER]
        return self.answer(status, kept, reply)

    do_GET = do_PUT = do_DELETE = do_HEAD = do_POST = do_PATCH = do_OPTIONS = route


# ---- The tests ----


class Run:
    def __init__(self, proxy, out):
        self.proxy, self.out = proxy, out
        self.results = []  # (group, name, verdict, seconds, requests)

    def test(self, group, exe, name, env, cwd=ROOT, label=None, expect=None, limit=900):
        """One test in its own process. Its verdict is what its result line says."""
        label = label or name
        before = self.proxy.total()
        began = time.time()
        try:
            p = subprocess.run([exe, name, "--exact", "--nocapture"], cwd=cwd, env=env, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, errors="replace", timeout=limit)
            output, verdict = p.stdout, result_of(p.stdout)
        except subprocess.TimeoutExpired as e:
            output = (e.stdout or b"").decode(errors="replace") if isinstance(e.stdout, bytes) else (e.stdout or "")
            verdict = f"TIMED OUT at {limit} s"
        took = time.time() - began
        (self.out / f"{group}.{label.replace(' ', '-')}.log").write_text(output)
        if expect is not None:
            good = verdict == "FAILED" and expect in output
            verdict = "failed at the check it attacks" if good else f"NOT AS IT SHOULD: {verdict}"
        ok = verdict == "passed" or verdict == "failed at the check it attacks"
        self.results.append((group, label, verdict, took, self.proxy.total() - before, ok))
        print(f"{clock()}  {group:10} {verdict:34} {took:7.1f} s  {label}", flush=True)
        return ok


def proxied_env(port):
    """What a test holds: dummy credentials, and a build-time endpoint that is this script's proxy."""
    env = base_env()
    env.pop("TEMPERD_LOCALSTACK_CONTAINER", None)
    env.pop("TEMPERD_S3_TEST_BUCKET", None)
    env["TEMPERD_LOCALSTACK_ENDPOINT"] = f"http://127.0.0.1:{port}"
    env["CARGO_BUILD_JOBS"] = "4"
    return env


def classification(exes):
    """Tests nobody has classified, and classified tests that no longer exist."""
    unclassified, gone = [], []
    wanted = {"localstack": set(STACK), "localstack_size": set(SIZE) | set(BIG), "localstack_load": set(PACED),
              "localstack_faults": set()}
    for file, exe in exes.items():
        known = wanted[file] | set(UNSUITED[file])
        present = set(listed(exe, False))
        unclassified += [f"{file}::{name}" for name in sorted(present - known)]
        gone += [f"{file}::{name}" for name in sorted(known - present)]
    return unclassified, gone


def run_bank(run, proxy_url, transfers, env, target):
    """apps/bank-actor end to end, with `run_e2e.py`'s verdicts, through the proxy."""
    began = time.time()
    before = run.proxy.total()
    here = ROOT / "apps" / "bank-actor"
    built = subprocess.run(["cargo", "build", "--release", "--locked", "-j", "4"], cwd=here, env=env,
                           stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    if built.returncode:
        run.results.append(("bank", "build", "FAILED", time.time() - began, 0, False))
        print(built.stderr)
        return
    sys.path.insert(0, str(here))
    import run_e2e

    class ThroughProxy(run_e2e.Started):
        def __init__(self, out):
            super().__init__(0, out)
            self.endpoint = proxy_url

        def container_up(self):
            pass

    out = run.out / "bank"
    out.mkdir()
    exe = str(target / "release" / "bank-actor")
    args = SimpleNamespace(sabotage="none", accounts=100, transfers=transfers, seed=1, port=0, victim=run_e2e.VICTIM,
                           call_timeout_ms=run_e2e.CALL_TIMEOUT_MS, out=str(out))
    started = ThroughProxy(out)
    began = time.time()
    verdict, ok = "no verdict", False
    try:
        subprocess.run([exe, "certs", "--dir", str(started.scratch / "tls"),
                        "--nodes", ",".join(map(str, run_e2e.FIRST_NODES + run_e2e.NEW_NODES))], check=True)
        verdicts = run_e2e.run(args, started, exe, out)
        red = [name for name, passed in verdicts.lines if not passed]
        ok = verdicts.all_passed()
        verdict = "passed" if ok else f"FAILED: {red}"
    except SystemExit as e:
        verdict = f"FAILED: {e}"
    finally:
        started.remove()
    run.results.append(("bank", f"{transfers} transfers, one node killed", verdict, time.time() - began,
                        run.proxy.total() - before, ok))
    print(f"{clock()}  bank       {verdict}", flush=True)


def print_list():
    print("Runs by default:\n\n  direct    crates/s3/tests/real_s3_contract.rs, every test, with no proxy")
    print(f"  contract  crates/s3/tests/real_s3.rs {CONTRACT_TEST}, then {len(ATTACKS)} sabotaged runs")
    for group, names in (("stack", STACK), ("size", SIZE)):
        print(f"\n  {group}:")
        print("\n".join(f"    {name}" for name in names))
    print("\nWith --include:")
    for option, names in OPTIONS.items():
        print(f"\n  {option}:")
        print("\n".join(f"    {name}" for name in names))
    print("\n  bank:\n    apps/bank-actor/run_e2e.py's run, on a release build")
    print("\nLeft out, and why:")
    for file, tests in UNSUITED.items():
        for name, why in tests.items():
            print(f"\n  {file}::{name}\n    {why}")


def write_summary(path, ctx):
    run, args = ctx["run"], ctx["args"]
    real = not args.endpoint
    results = run.results if run else []
    failed = [r for r in results if not r[5]]
    proxy = run.proxy if run else None
    lines = ["# temperd against S3", ""]
    if real:
        lines.append(f"**This run was against real S3: `{ctx['base']}`.** No run before the commit below had been, so read a "
                     "failure as a possible fault in this script too.")
    else:
        lines.append(f"**This was not a run against AWS.** It used `{ctx['base']}`, from `--endpoint`. As far as this script's "
                     "docstring knows, the real run has never happened, and a pass here says nothing about AWS.")
    verdict = "PASSED" if ctx["passed"] else "FAILED"
    lines += ["", f"**Verdict: {verdict}.** {len(results) - len(failed)} of {len(results)} checks as they should be.", "",
              f"- Command: `{ctx['command']}`",
              f"- Commit: `{ctx['commit']}`",
              f"- Started {clock(ctx['began'])}, ended {clock()}",
              f"- Bucket `{args.bucket}`, region `{args.region}`",
              f"- This run's prefix: `{ctx['run_prefix']}/`", ""]
    lines += ["## Clean-up", "", ctx["cleanup"], ""]
    lines += ["## Results", "", "| Group | Test | Verdict | Seconds | Requests through the proxy |", "| --- | --- | --- | --- | --- |"]
    lines += [f"| {g} | `{n}` | {v} | {t:.1f} | {q:,} |" for g, n, v, t, q, _ in results]
    lines += [""]
    if ctx.get("stopped"):
        lines += ["## Stopped early", "", ctx["stopped"], ""]
    if proxy:
        c = proxy.counts
        cost = sum(c[k] * price / 1000 for k, price in PRICE_PER_1000.items())
        lines += ["## Requests", "",
                  f"Through the proxy: {c['PUT']:,} writes, {c['GET']:,} reads, {c['LIST']:,} listings, {c['DELETE']:,} deletes, "
                  f"{proxy.bytes_in:,} bytes up, {proxy.bytes_out:,} bytes down. About ${cost:.2f} at list prices as I remember "
                  "them, unchecked. `direct` and the clean-up aren't in that, and add about 60 requests and one listing per 1,000 "
                  "objects.", "",
                  f"Refused by the proxy: {c['refused']}. Never sent because of `--max-requests`: {c['capped']}. Couldn't reach the "
                  f"bucket: {c['unreachable']}. Every request is in `proxy-requests.log`.", ""]
    if ctx["unclassified"] or ctx["gone"]:
        lines += ["## Classification problems", ""]
        lines += [f"- Not run, nobody has classified it: `{n}`" for n in ctx["unclassified"]]
        lines += [f"- Classified here, no longer in the file: `{n}`" for n in ctx["gone"]]
        lines += [""]
    lines += ["## Left out on purpose", "", "| Test | Why |", "| --- | --- |"]
    lines += [f"| `{file}::{name}` | {why} |" for file, tests in UNSUITED.items() for name, why in tests.items()]
    not_included = [o for o in (*OPTIONS, "bank") if o not in args.include]
    lines += ["", f"Not asked for with `--include`: {', '.join(not_included) or 'none'}.", "",
              "## Read before trusting this", "",
              "- Everything but `direct` went through a proxy in Python with a new connection per request, so no time here is S3's.",
              "- `Bucket::new` forces path-style addressing, and so does this script.",
              "- Each test's bucket is a folder under this run's prefix, so bucket-level behaviour isn't tested.",
              "- `ownership_control_*` and `timers_control_a_held_entry_*` hold requests at their test's local proxy, as they do on LocalStack.",
              "- The signing was checked against AWS's published examples. Only a real run shows AWS accepting it.", ""]
    path.write_text("\n".join(lines))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bucket")
    parser.add_argument("--region")
    parser.add_argument("--prefix", help="required. Everything goes under a fresh folder inside this")
    parser.add_argument("--endpoint", help="another server instead of s3.<region>.amazonaws.com, such as a LocalStack")
    parser.add_argument("--out", help="where the summary and logs go. A new folder under the target directory if not given")
    parser.add_argument("--include", action="append", default=[], choices=[*OPTIONS, "bank"], help="what's left out unless asked for")
    parser.add_argument("--bank-transfers", type=int, default=1000,
                        help="below about 500 the load can end before the kill, and the kill's verdict fails for that reason")
    parser.add_argument("--filter", default="", help="run only the tests with this text in their names")
    parser.add_argument("--keep", action="store_true", help="leave the run's objects in the bucket")
    parser.add_argument("--proxy-port", type=int, default=45790, help="built into the tests, so a change rebuilds them")
    parser.add_argument("--max-requests", type=int, default=200_000, help="past this the proxy sends nothing more to the bucket")
    parser.add_argument("--list", action="store_true", help="print what runs and what's left out and why. No network, no credentials")
    parser.add_argument("--self-check", action="store_true", help="check the signing against AWS's published examples")
    args = parser.parse_args()

    self_check()
    if args.self_check:
        print("The signing matches AWS's four published examples.")
        return 0
    if args.list:
        print_list()
        return 0

    missing = [flag for flag, value in (("--bucket", args.bucket), ("--region", args.region), ("--prefix", args.prefix)) if not value]
    if missing:
        print(f"refusing to run without {', '.join(missing)}: everything this does goes under a prefix in one bucket", file=sys.stderr)
        return 2
    prefix = args.prefix.rstrip("/")
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*(/[A-Za-z0-9._-]+)*", prefix) or any(s in (".", "..") for s in prefix.split("/")):
        print(f"refusing the prefix {args.prefix!r}: it needs letters, digits, dots, dashes and underscores, in folders", file=sys.stderr)
        return 2
    if not re.fullmatch(r"[a-z0-9][a-z0-9.-]{1,61}[a-z0-9]", args.bucket):
        print(f"refusing the bucket name {args.bucket!r}", file=sys.stderr)
        return 2
    if not re.fullmatch(r"[a-z0-9-]+", args.region):
        print(f"refusing the region {args.region!r}", file=sys.stderr)
        return 2
    if args.endpoint and urlsplit(args.endpoint).scheme not in ("http", "https"):
        print(f"refusing the endpoint {args.endpoint!r}: it needs http:// or https://", file=sys.stderr)
        return 2
    key, secret, token = (os.environ.get(n) for n in ("AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN"))
    if not (key and secret):
        if not args.endpoint:
            print("refusing to run with no AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY in the environment", file=sys.stderr)
            return 2
        key, secret, token = "test", "test", None

    os.nice(19)
    began = now()
    base = args.endpoint.rstrip("/") if args.endpoint else f"https://s3.{args.region}.amazonaws.com"
    run_prefix = f"{prefix}/run-{began.strftime('%Y%m%dT%H%M%S')}-EST-{secrets.token_hex(4)}"
    env = proxied_env(args.proxy_port)
    target = Path(env["CARGO_TARGET_DIR"])
    out = Path(args.out) if args.out else target / "real-s3-runs" / began.strftime("%Y%m%d-%H%M%S")
    out.mkdir(parents=True, exist_ok=True)
    upstream = Upstream(base, args.bucket, args.region, key, secret, token)
    head = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT, stdout=subprocess.PIPE, text=True).stdout.strip()
    dirty = subprocess.run(["git", "status", "--porcelain"], cwd=ROOT, stdout=subprocess.PIPE, text=True).stdout.strip()
    ctx = dict(args=args, run=None, base=base, run_prefix=run_prefix, began=began, passed=False, unclassified=[], gone=[],
               cleanup="Nothing was written, because the run stopped before its first test.",
               command=" ".join(["python3", "scripts/real_s3_tests.py", *sys.argv[1:]]),
               commit=head + (" with uncommitted changes" if dirty else ""))

    preflight(upstream, run_prefix)
    print(f"{clock()}  {base}, bucket {args.bucket}, under {run_prefix}/. Out: {out}", flush=True)
    try:
        proxy = Proxy(args.proxy_port, upstream, run_prefix, args.max_requests, out / "proxy-requests.log")
    except OSError as e:
        print(f"refusing to run: port {args.proxy_port} on 127.0.0.1 is taken, and it's built into the tests. {e}", file=sys.stderr)
        return 2
    threading.Thread(target=proxy.serve_forever, daemon=True).start()
    proxy_url = f"http://127.0.0.1:{args.proxy_port}"
    run = Run(proxy, out)
    ctx["run"] = run
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("terminated"))

    wrote = False
    try:
        # Everything is built before anything is written, so a build that fails costs nothing.
        direct_build = dict(env, TEMPERD_S3_DIRECT_BUCKET=args.bucket, TEMPERD_S3_DIRECT_PREFIX=f"{run_prefix}/direct")
        direct = build(["-p", "temperd-s3", "--test", "real_s3_contract"], direct_build)["real_s3_contract"]
        contract = build(["-p", "temperd-s3", "--test", "real_s3"], dict(env, TEMPERD_S3_TEST_BUCKET=LOCAL_BUCKET))["real_s3"]
        files = ["localstack", "localstack_size", "localstack_load", "localstack_faults"]
        flags = ["-p", "temperd-runtime", *(f for file in files for f in ("--test", file)), "--profile", "timed"]
        exes = build(flags, env)
        ctx["unclassified"], ctx["gone"] = classification(exes)

        direct_env = base_env()
        direct_env.update(AWS_ACCESS_KEY_ID=key, AWS_SECRET_ACCESS_KEY=secret, AWS_REGION=args.region)
        if token:
            direct_env["AWS_SESSION_TOKEN"] = token
        if args.endpoint:
            direct_env["AWS_ENDPOINT_URL"] = args.endpoint
        s3_dir = ROOT / "crates" / "s3"
        wrote = True
        for name in listed(direct, False):
            if args.filter in name:
                run.test("direct", direct, name, direct_env, s3_dir)

        if args.filter in CONTRACT_TEST:
            plain = dict(env, AWS_ENDPOINT_URL=proxy_url)
            if run.test("contract", contract, CONTRACT_TEST, plain, s3_dir, label="as written", limit=1800):
                for label, (strip, expected) in ATTACKS.items():
                    port = sabotage_proxy(("127.0.0.1", args.proxy_port), strip)
                    run.test("contract", contract, CONTRACT_TEST, dict(env, AWS_ENDPOINT_URL=f"http://127.0.0.1:{port}"), s3_dir,
                             label=label, expect=expected, limit=1800)

        for group, file, names in (("stack", "localstack", STACK), ("size", "localstack_size", SIZE)):
            for name in names:
                if args.filter in name:
                    run.test(group, exes[file], name, env)
        for option in args.include:
            if option in OPTIONS:
                for name in OPTIONS[option]:
                    if args.filter in name:
                        run.test(option, exes[FILE_OF_OPTION[option]], name, env, limit=3600)
        if "bank" in args.include:
            run_bank(run, proxy_url, args.bank_transfers, env, target)
    except BaseException as e:
        ctx["stopped"] = f"{type(e).__name__}: {e}"
        print(f"stopped early: {ctx['stopped']}", file=sys.stderr)
    finally:
        proxy.shutdown()
        proxy.log.close()
        if not wrote:
            cleaned = True
        elif args.keep:
            ctx["cleanup"] = f"Kept, because of `--keep`. Everything from this run is under `{run_prefix}/`."
            cleaned = True
        else:
            deleted, left, problem = clean_up(upstream, run_prefix)
            cleaned = not problem and left == []
            if cleaned:
                ctx["cleanup"] = f"Deleted {deleted:,} objects, all under `{run_prefix}/`, and a listing then found none."
            else:
                ctx["cleanup"] = (f"**Not clean.** Deleted {deleted:,}. Left: {'unknown' if left is None else len(left)}. {problem or ''} "
                                  f"Whatever remains is under `{run_prefix}/`.")
        passed = (run.results and all(r[5] for r in run.results) and cleaned and "stopped" not in ctx
                  and not ctx["unclassified"] and not ctx["gone"] and proxy.counts["capped"] == 0)
        ctx["passed"] = bool(passed)
        write_summary(out / "summary.md", ctx)
        print(f"{clock()}  {'PASSED' if passed else 'FAILED'}. {ctx['cleanup']}\nSummary: {out / 'summary.md'}", flush=True)
    return 0 if ctx["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
