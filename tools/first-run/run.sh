#!/bin/bash
# The first run of the production binaries: tools/first-run/run.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys> [what ends the last life]
# From a checkout with temper-serve, temper-admission and temper-seeds built. Bucket, admission and node are separate processes. Every
# key is made here, for this run, and nothing prints one. The last life ends by kill -9, or by the command named, after
# which it waits for the node to end by itself.
# FIRST_RUN_NO_APP=1 starts the later life with no --app too, so that node finds both apps in its store after boot: the
# path an app installed through the front takes on every restart (DST finding 189).
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4 ends_last_life=${5:-}
built=${CARGO_TARGET_DIR:-$root/target}/debug
# Admission's pinned tools, where a workspace keeps them, with the toolchain's own rustc and not what stands in for it, and
# the seed program built beside admission, which the lock pins by admission's own source tree.
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
spec=$root/docs/first-run/spec.qnt
port=${FIRST_RUN_PORT:-18080}
url=http://127.0.0.1:$port
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores"
# A node holds files open for each actor, and a shell's default of 1,024 is past about 75 actors.
ulimit -n "$(ulimit -Hn)"
keys=$base/keys
chmod 700 "$keys"
pid=

# ---- what is made for this run ----
umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
read -r ox2 oy2 < <($token key "$keys/other.pem")
operator=https://operator.first-run.invalid/ site=https://site.first-run.invalid/ other=https://other.first-run.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ann >"$keys/ann.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ann first-run-agent >"$keys/agent.token"
$token sign "$keys/site.pem" k1 "$site" records subject-dan first-run-agent >"$keys/stranger.token"
$token sign "$keys/site.pem" k1 "$site" records subject-cara >"$keys/cara.token"
$token sign "$keys/other.pem" k1 "$other" records subject-bea >"$keys/bea.token"
"$root/tools/first-run/node-keys.sh" "$keys"
umask 022

# ---- the node, as its own process ----
now_ms() { python3 -I -c 'import time; print(time.monotonic_ns() // 1_000_000)'; }
# How long a node gives no deploy's answer after it starts (S-EVOLVE-03): its own
# `older_life_uploads_land_within_ms` (crates/temper-ir/src/limits.rs), read from this tree.
fence=$(python3 -I - "$root/crates/temper-ir/src/limits.rs" <<'EOF'
import re, sys
text = open(sys.argv[1]).read()
body = re.search(r"pub const fn older_life_uploads_land_within_ms\(\) -> u64 \{(.*?)\n\}", text, re.S)
if body is None:
    print(0)
    sys.exit(0)
made = "letskew=ALLOWED_CLOCK_SKEW.value().0.saturating_mul(2);UPLOAD_VALID.value().0" \
    ".saturating_add(UPLOAD_LANDS_WITHIN.value().0).saturating_add(skew)"
if re.sub(r"\s", "", body.group(1)) != made:
    sys.exit(3)
def ms(name):
    found = re.search(r"pub const " + name + r": Limit<Milliseconds> = Limit::new\(\s*\"[^\"]*\",\s*Milliseconds\(([\d_]+)\)", text)
    if found is None:
        sys.exit(3)
    return int(found.group(1).replace("_", ""))
print(ms("UPLOAD_VALID") + ms("UPLOAD_LANDS_WITHIN") + 2 * ms("ALLOWED_CLOCK_SKEW"))
EOF
) || { echo "first-run: could not read older_life_uploads_land_within_ms from crates/temper-ir/src/limits.rs"; exit 1; }
started=0
start_node() {
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$bucket_keys" --node 1 --data "$base/data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --messaging ":$((port + 1))" --node-authority "$keys/node-authority.pem" \
        --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" --stores "$base/stores" "$@" \
        >>"$base/out/node.log" 2>&1 &
    pid=$!
    echo "\$ temper-serve --listen :$port --bucket-endpoint $endpoint --bucket $bucket --data $base/data --stores $base/stores $*  # pid $pid"
}
wait_for_life() {
    for _ in $(seq 1 900); do
        if [ "$(grep -c 'listening on' "$base/out/node.log")" -ge "$1" ]; then
            started=$(now_ms)
            return 0
        fi
        kill -0 "$pid" 2>/dev/null || { echo "the node exited"; tail -n 20 "$base/out/node.log"; exit 1; }
        sleep 0.2
    done
    echo "the node did not come up"; exit 1
}

# ---- one request; a credential goes in a file curl reads, so no command line shows it ----
n=0
call() { # <who> <method> <path> [file holding the body]
    local who=$1 method=$2 path=$3 body=${4:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    { [ "$who" = none ] || printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")"; } >"$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: first-run-$n" --data-binary "@${body:-/dev/null}")
    fi
    code=$(curl -sS --max-time 120 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }

# ---- one life, in a bucket no earlier run used, since a cluster's log keeps its first platform issuer, with no app: a tenant, an issuer, and an app. This node learns that app as it runs ----
start_node
wait_for_life 1
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill -9 "$pid"; exit 1; }
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
call platform POST /tenants "$(body '{}')"
elsewhere=$(said tenant)
call platform POST "/tenants/$elsewhere/issuers" "$(body "{\"issuer\":\"$other\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$ox2\",\"y\":\"$oy2\"}],\"signs_people_in\":true}")"
call ann POST /apps "$(body '{"readable_name":"notes"}')"
app=$(said app)
[ -n "$app" ] || { echo "no app"; kill -9 "$pid"; exit 1; }
# A key prefix writes an id at one width, and an answer's id drops what leads it.
width() { printf '%32s' "$1" | tr ' ' 0; }
prefix="t$(width "$tenant")-a$(width "$app")-"
call ann POST /apps "$(body '{"readable_name":"no verdict for this one"}')"
unadmitted=$(said app)
unadmitted_prefix="t$(width "$tenant")-a$(width "$unadmitted")-"
record="/apps/$app/tdata/Note('first')"
second="/apps/$app/tdata/Note('second')" third="/apps/$app/tdata/Note('third')" fourth="/apps/$app/tdata/Note('fourth')"

# ---- admission, a program of its own, writing to the app's own store ----
store=$base/stores/$prefix
echo "\$ temper-admission --bundle docs/first-run/spec.qnt --store $store"
PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$store" | tee "$base/out/admission"
echo "exit ${PIPESTATUS[0]}"
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || exit 1

# ---- no restart: the same running node takes the app's deploy. A deploy answers at once (decision 191 (o)), so its
# caller sends it again under the same key, which is answered from the first, until it hears the node has it. A caller
# that may read its app's status waits on that instead (checks/44-serve-status) ----
call ann POST "$record/App.write" "$(body '{"says":"before any bundle"}')"
call ann POST "/apps/$app/bundles" "$spec"
asks=0
fenced=$((started + fence + 5000))
while ! grep -q '"nodes_confirmed":true' "$base/out/said"; do
    at=$(now_ms)
    [ "$at" -ge "$fenced" ] && [ "$asks" -ge 40 ] && break
    sleep 0.5
    asks=$((asks + 1))
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/ann.token")" >"$keys/curl.conf"
    code=$(curl -sS --max-time 120 --config "$keys/curl.conf" -o "$base/out/said" -w '%{http_code}' -X POST \
        -H "Idempotency-Key: first-run-$n" --data-binary "@$spec" "$url/apps/$app/bundles")
    echo "again, under the same key: $code $(cat "$base/out/said")"
done
# The platform gives the app's maker its `owner` role, as UniKon's control plane gives each installer, through the
# platform's grant route, which the library's built-in statements permit (S-POLICY-09, decision 192 (d)).
call platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
call ann POST "$record/App.write" "$(body '{"says":"written over real http"}')"
call ann GET "$record"
call ann GET "/apps/$app/\$metadata"
call agent POST "$record/App.amend" "$(body '{"says":"an agent may not"}')"
call agent GET "$record"
# A caller with no permit hears one answer of a record there and of one that isn't (Sesh, decision 99).
never="/apps/$app/tdata/Note('never-written')"
call stranger POST "$record/App.write" "$(body '{"says":"an agent of no one granted may not"}')"
call stranger POST "$never/App.write" "$(body '{"says":"an agent of no one granted may not"}')"
call agent GET "$never"
# An agent acting for the owner holds the owner's grants (Sesh, decision 134): it makes a note, and closes none, since
# no one has given the owner the closer role.
by_an_agent="/apps/$app/tdata/Note('by-an-agent')"
call agent POST "$by_an_agent/App.write" "$(body '{"says":"made by the owner'"'"'s agent"}')"
call agent POST "$by_an_agent/App.close" "$(body '{}')"
call bea POST "$record/App.amend" "$(body '{"says":"another tenant may not"}')"
call platform POST "$record/App.amend" "$(body '{"says":"the platform may not"}')"
call none POST "$record/App.amend" "$(body '{"says":"no one may not"}')"
call ann GET "$record"

# ---- a role is a grant on the app's control actor's log, which its owner gives by naming a subject ----
call ann POST "$second/App.write" "$(body '{"says":"only a closer closes this"}')"
call cara POST "$second/App.close" "$(body '{}')"
# Only an owner or a closer makes a note, so Cara may not, until she is given the role.
fifth="/apps/$app/tdata/Note('fifth')" sixth="/apps/$app/tdata/Note('sixth')"
call cara POST "$fifth/App.write" "$(body '{"says":"a closer makes this"}')"
call ann POST "/apps/$app/grants" "$(body '{"subject":"subject-who-never-signed-in","ownership":true}')"
call ann POST "/apps/$app/grants" "$(body '{"subject":"subject-cara","role":"closer"}')"
sleep 1
call cara POST "$second/App.close" "$(body '{}')"
# A role's first move, on a record that has no files, goes through the node's request handler under the grant.
call cara POST "$fifth/App.write" "$(body '{"says":"a closer makes this"}')"

# ---- the node dies, and comes back on the same disk and bucket ----
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
# ---- told at its start of a second app, whose verdicts directory holds none ----
serving=(--app "$prefix" "$hash" "$store/$hash" --app "$unadmitted_prefix" "$hash" "$base/stores/no-verdict-was-written"
    --overdue-fires "$prefix" 4 "this first run's one small node" 2 "its bucket is one process on this machine")
if [ -n "${FIRST_RUN_NO_APP:-}" ]; then
    start_node
else
    start_node "${serving[@]}"
fi
wait_for_life 2
call ann GET "$record"
call ann POST "$record/App.amend" "$(body '{"says":"amended by a later life"}')"
call ann GET "$record"
# A later life reads the same log, and a role taken is gone.
call ann POST "$third/App.write" "$(body '{"says":"closed under the grant"}')"
call ann POST "$fourth/App.write" "$(body '{"says":"not closed once it is taken"}')"
call cara POST "$third/App.close" "$(body '{}')"
call ann POST "/apps/$app/grants/take" "$(body '{"subject":"subject-cara","role":"closer"}')"
sleep 1
call cara POST "$fourth/App.close" "$(body '{}')"
call cara POST "$sixth/App.write" "$(body '{"says":"not made once it is taken"}')"
# With no role she hears the same of a note already closed and of one that was never written.
call cara POST "$third/App.close" "$(body '{}')"
call cara POST "$never/App.close" "$(body '{}')"
# No verdict was written for the second app, so nothing of it is served.
call ann POST "/apps/$unadmitted/bundles" "$spec"
call ann POST "/apps/$unadmitted/tdata/Note('first')/App.write" "$(body '{"says":"no bundle runs this"}')"

if [ -n "$ends_last_life" ]; then
    echo "\$ $ends_last_life"
    $ends_last_life >/dev/null
    for _ in $(seq 1 300); do
        kill -0 "$pid" 2>/dev/null || break
        sleep 0.2
    done
    if kill -0 "$pid" 2>/dev/null; then
        echo "the node did not end"; kill -9 "$pid"
    fi
    wait "$pid"
    echo "the node ended by itself, exit $?"
else
    echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
fi
rm -f "$keys/curl.conf"
