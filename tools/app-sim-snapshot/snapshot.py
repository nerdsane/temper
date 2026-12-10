#!/usr/bin/env python3
"""Read-only per-actor snapshot of a Temper V2 app through its read authorizer (Unit 4).

Reads declared sets from `GET /apps/{app}/openapi.json`, pages every set via
`GET /apps/{app}/tdata/{Set}`, attempts `GET /apps/{app}/grants` (or loads
`--grants <file>`), and writes the app-sim `snapshot` ({actor -> records}) and
`grants` JSON.

Read-actor listings are a per-actor cut, NOT a consistent cut across actors.
Credentials are read only from `--token-file` or `--token-env` and never printed.
"""

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

CUT_NOTE = (
    "Per-actor cut, not across actors: read-authorization listings reflect each actor's "
    "own log position when read, not an atomic cross-actor cut."
)
DEFAULT_PAGE_SIZE = 1000  # PAGE_ROWS in crates/temper-ir/src/limits.rs


def load_token(token_file, token_env):
    if token_file and token_env:
        raise SystemExit("error: pass at most one of --token-file or --token-env")
    if token_file:
        with open(token_file, "r", encoding="utf-8") as fh:
            token = fh.read().strip()
        if not token:
            raise SystemExit(f"error: token file is empty: {token_file}")
        return token
    if token_env:
        token = os.environ.get(token_env, "").strip()
        if not token:
            raise SystemExit(f"error: token env var is unset or empty: {token_env}")
        return token
    return None


def http_get_json(base_url, path, token, timeout, pinned_bundle=None, allow_404=False, raw_path=False):
    encoded = path if raw_path else urllib.parse.quote(path, safe="/()'$?=&,:+%-._~")
    headers = {"Accept": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    if pinned_bundle:
        headers["x-temper-pinned-version"] = pinned_bundle
    req = urllib.request.Request(base_url.rstrip("/") + encoded, headers=headers, method="GET")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            resp_headers = {k.lower(): v for k, v in resp.headers.items()}
            return resp.status, json.loads(resp.read().decode("utf-8")), resp_headers
    except urllib.error.HTTPError as err:
        raw = err.read().decode("utf-8", errors="replace")
        if allow_404 and err.code == 404:
            try:
                return 404, json.loads(raw), {}
            except json.JSONDecodeError:
                return 404, {"raw": raw}, {}
        raise SystemExit(f"error: GET {path} -> HTTP {err.code}: {raw[:400]}") from None
    except urllib.error.URLError as err:
        raise SystemExit(f"error: GET {path} failed: {err.reason}") from None


def discover_app(base_url, app_id, token, timeout):
    _, doc, headers = http_get_json(base_url, f"/apps/{app_id}/openapi.json", token, timeout)
    bundle_hash = (doc.get("info") or {}).get("version") or headers.get("x-temper-bundle")
    if not bundle_hash:
        raise SystemExit("error: openapi.json missing info.version / x-temper-bundle")
    sets = []
    for route_path in (doc.get("paths") or {}).keys():
        if route_path.startswith("/tdata/"):
            tail = route_path[len("/tdata/") :]
            if tail and "/" not in tail and "(" not in tail and not tail.startswith("$"):
                sets.append(tail)
    return bundle_hash, sorted(set(sets))


def fetch_set(base_url, app_id, set_name, token, timeout, page_size, pinned_bundle):
    rows, seen_cursors, reported_count, index_position, pages = [], set(), None, None, 0
    path = f"/apps/{app_id}/tdata/{set_name}?$top={page_size}&$count=true"
    while True:
        _, page, headers = http_get_json(base_url, path, token, timeout, pinned_bundle=pinned_bundle)
        pages += 1
        page_bundle = headers.get("x-temper-bundle")
        if pinned_bundle and page_bundle and page_bundle != pinned_bundle:
            raise SystemExit(f"error: bundle changed mid-snapshot ({pinned_bundle} -> {page_bundle})")
        if reported_count is None and "count" in page:
            reported_count = page["count"]
        if "index_position" in page:
            index_position = page["index_position"]
        page_rows = page.get("rows")
        if not isinstance(page_rows, list):
            raise SystemExit(f"error: unexpected list response for {set_name}: missing rows")
        rows.extend(page_rows)
        next_link = page.get("next")
        if not next_link:
            break
        if next_link in seen_cursors:
            raise SystemExit(f"error: pagination cursor repeated for {set_name}")
        seen_cursors.add(next_link)
        if next_link.startswith("/"):
            path = next_link
        elif next_link.startswith("?"):
            path = f"/apps/{app_id}/tdata/{set_name}{next_link}"
        else:
            path = f"/apps/{app_id}/tdata/{set_name}?{next_link}"
    return rows, reported_count, index_position, pages


def fetch_grants(base_url, app_id, token, timeout, grants_file):
    if grants_file:
        with open(grants_file, "r", encoding="utf-8") as fh:
            parsed = json.load(fh)
        grants = parsed["grants"] if isinstance(parsed, dict) and "grants" in parsed else parsed
        if not isinstance(grants, list):
            raise SystemExit(f"error: grants file must hold a JSON array: {grants_file}")
        return grants, "file", None

    status, body, _ = http_get_json(base_url, f"/apps/{app_id}/grants", token, timeout, allow_404=True)
    if status == 200:
        grants = body["grants"] if isinstance(body, dict) and "grants" in body else body
        if not isinstance(grants, list):
            raise SystemExit("error: GET /apps/{app}/grants did not return a JSON array")
        return grants, "node", None

    code = body.get("code", "not_found") if isinstance(body, dict) else "not_found"
    note = (
        f"node returned HTTP 404 ({code}) for GET /apps/{app_id}/grants; "
        "V2 exposes no read-authorization route for app grants (pass --grants <file> when needed)."
    )
    return [], "unavailable", note


def verify_records(base_url, app_id, snapshot, token, timeout, pinned_bundle):
    checked = 0
    for actor, records in snapshot.items():
        for rec in records:
            seg = urllib.parse.quote(f"{rec['set']}('{rec['id']}')", safe="-._~()'")
            path = f"/apps/{app_id}/tdata/{seg}"
            _, single, _ = http_get_json(
                base_url, path, token, timeout, pinned_bundle=pinned_bundle, raw_path=True
            )
            if single.get("fields") != rec["fields"]:
                raise SystemExit(f"error: verify mismatch on {rec['set']}('{rec['id']}') fields")
            if single.get("position") != rec["position"]:
                raise SystemExit(
                    f"error: verify mismatch on {rec['set']}('{rec['id']}') position: "
                    f"snapshot={rec['position']} read={single.get('position')}"
                )
            if single.get("chain_head") != rec["chain_head"]:
                raise SystemExit(f"error: verify mismatch on {rec['set']}('{rec['id']}') chain_head")
            if not str(single.get("actor", "")).endswith(actor):
                raise SystemExit(
                    f"error: verify mismatch on {rec['set']}('{rec['id']}') actor: "
                    f"snapshot={actor} read={single.get('actor')}"
                )
            checked += 1
    return checked


def build_snapshot(args):
    token = load_token(args.token_file, args.token_env)
    bundle_hash, discovered_sets = discover_app(args.url, args.app, token, args.timeout)
    sets = args.sets if args.sets else discovered_sets
    pinned = None if args.no_pin else bundle_hash

    by_actor_key, counts_by_set, reported_counts, index_positions, pages_by_set = {}, {}, {}, {}, {}
    for set_name in sets:
        rows, reported, index_pos, pages = fetch_set(
            args.url, args.app, set_name, token, args.timeout, args.page_size, pinned
        )
        pages_by_set[set_name] = pages
        if reported is not None:
            reported_counts[set_name] = reported
        if index_pos is not None:
            index_positions[set_name] = index_pos
        set_keys = set()
        for row in rows:
            key = (row["actor"], set_name, row["id"])
            set_keys.add(key)
            entry = {
                "set": set_name,
                "id": row["id"],
                "position": row["position"],
                "chain_head": row["chain_head"],
                "fields": row["fields"],
            }
            prev = by_actor_key.get(key)
            if prev is None or entry["position"] >= prev["position"]:
                by_actor_key[key] = entry
        counts_by_set[set_name] = len(set_keys)

    snapshot = {}
    for (actor, _, _), entry in sorted(by_actor_key.items()):
        snapshot.setdefault(actor, []).append(entry)

    grants, grants_source, grants_note = fetch_grants(args.url, args.app, token, args.timeout, args.grants)
    verified = (
        verify_records(args.url, args.app, snapshot, token, args.timeout, pinned) if args.verify else None
    )

    doc = {
        "app": args.app,
        "bundle_hash": bundle_hash,
        "cut": "per_actor",
        "cut_note": CUT_NOTE,
        "captured_at_ms": int(time.time() * 1000),
        "counts": {
            "actors": len(snapshot),
            "records": sum(len(recs) for recs in snapshot.values()),
            "by_set": counts_by_set,
            "reported_by_set": reported_counts,
            "pages_by_set": pages_by_set,
        },
        "index_positions": index_positions,
        "grants_source": grants_source,
        "snapshot": snapshot,
        "grants": grants,
    }
    if grants_note:
        doc["grants_note"] = grants_note
    if verified is not None:
        doc["verified_records"] = verified
    return doc


def parse_args(argv):
    p = argparse.ArgumentParser(
        description="Read-only per-actor snapshot of a Temper V2 app through its read authorizer."
    )
    p.add_argument("--url", required=True, help="Base URL of the Temper V2 node")
    p.add_argument("--app", required=True, help="App id (32-hex)")
    p.add_argument("--token-file", help="Path to file holding Bearer token (never printed)")
    p.add_argument("--token-env", help="Env var holding Bearer token (never printed)")
    p.add_argument("--set", dest="sets", action="append", help="Record set (repeatable; defaults to all)")
    p.add_argument("--page-size", type=int, default=DEFAULT_PAGE_SIZE, help=f"Rows per page (1..={DEFAULT_PAGE_SIZE})")
    p.add_argument("--grants", help="Optional JSON file providing app grants")
    p.add_argument("--out", help="Write JSON output to file (default: stdout)")
    p.add_argument("--timeout", type=float, default=60.0, help="HTTP timeout in seconds")
    p.add_argument("--no-pin", action="store_true", help="Do not send x-temper-pinned-version header")
    p.add_argument("--verify", action="store_true", help="Read back every record and verify exact match")
    args = p.parse_args(argv)
    if not (1 <= args.page_size <= DEFAULT_PAGE_SIZE):
        p.error(f"--page-size must be between 1 and {DEFAULT_PAGE_SIZE}")
    return args


def main(argv=None):
    args = parse_args(argv if argv is not None else sys.argv[1:])
    doc = build_snapshot(args)
    encoded = json.dumps(doc, indent=2, sort_keys=True) + "\n"
    if args.out:
        with open(args.out, "w", encoding="utf-8") as fh:
            fh.write(encoded)
    else:
        sys.stdout.write(encoded)

    counts = doc["counts"]
    print(
        f"app-sim-snapshot: app={doc['app']} bundle={doc['bundle_hash']} "
        f"actors={counts['actors']} records={counts['records']} "
        f"by_set={counts['by_set']} grants={len(doc['grants'])} ({doc['grants_source']})",
        file=sys.stderr,
    )
    print(f"app-sim-snapshot: {CUT_NOTE}", file=sys.stderr)
    if doc.get("grants_note"):
        print(f"app-sim-snapshot: grants: {doc['grants_note']}", file=sys.stderr)
    if "verified_records" in doc:
        print(
            f"app-sim-snapshot: verified {doc['verified_records']}/{counts['records']} records via single-record GET",
            file=sys.stderr,
        )


if __name__ == "__main__":
    main()
