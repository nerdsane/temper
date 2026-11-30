#!/bin/bash
# An app used as its users would: tools/first-run/orders.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys>
# From a checkout with temper-serve, temper-admission and temper-check built, on a bucket no earlier run used. The spec is
# what its author wrote, and its marked part is written by the production generator, as an author's tool does before
# proposing it. Bucket, admission and node are separate processes, every key is made here, and nothing prints one.
# docs/used-as-a-user/wire-node-b.md says what it did.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4
built=${CARGO_TARGET_DIR:-$root/target}/debug
# What the crates fill.rs links depend on: under the build directory a runner names (CARGO_BUILD_BUILD_DIR), where cargo
# keeps every crate's own output, and only each package asked for is copied up beside the target's debug directory.
deps=${CARGO_BUILD_BUILD_DIR:-${CARGO_TARGET_DIR:-$root/target}}/debug/deps
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$PATH
token="python3 -I $root/tools/first-run/token.py"
authored=$root/docs/first-run/orders.qnt
spec=$1/orders.qnt
port=${FIRST_RUN_PORT:-18090}
url=http://127.0.0.1:$port
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores"
ulimit -n "$(ulimit -Hn)"
keys=$base/keys
chmod 700 "$keys"
pid=

umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
operator=https://operator.first-run.invalid/ site=https://site.first-run.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ann >"$keys/ann.token"
$token sign "$keys/site.pem" k1 "$site" records subject-bea >"$keys/bea.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ann a-program >"$keys/agent.token"
umask 022

start_node() {
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$bucket_keys" --node 1 --data "$base/data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" "$@" >>"$base/out/node.log" 2>&1 &
    pid=$!
    echo "\$ temper-serve --listen :$port --bucket $bucket $(printf '%s ' "$@" | sed "s#$base/##g")  # pid $pid"
}
wait_for_life() {
    for _ in $(seq 1 900); do
        [ "$(grep -c 'listening on' "$base/out/node.log")" -ge "$1" ] && return 0
        kill -0 "$pid" 2>/dev/null || { echo "the node exited"; tail -n 20 "$base/out/node.log"; exit 1; }
        sleep 0.2
    done
    echo "the node did not come up"; exit 1
}
n=0
# <who> <method> <path> [body, or @ and a file whose bytes are the body] [key]: prints what it asked and what it heard,
# with how long that took.
call() {
    local who=$1 method=$2 path=$3 body=${4:-} key=${5:-} conf args=() out timed
    n=$((n + 1))
    key=${key:-orders-$n}
    conf=$(mktemp "$keys/curl.XXXXXX")
    out=$(mktemp "$base/out/said.XXXXXX")
    { [ "$who" = none ] || printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")"; } >"$conf"
    if [ "$method" = POST ] && [ "${body:0:1}" = @ ]; then
        args=(-X POST -H "Idempotency-Key: $key" --data-binary "$body")
    elif [ "$method" = POST ]; then
        printf '%s' "$body" >"$out.body"
        args=(-X POST -H "Idempotency-Key: $key" --data-binary "@$out.body")
    fi
    timed=$(curl -sS --globoff --max-time 400 --config "$conf" -o "$out" -w '%{http_code} %{time_total}' "${args[@]}" "$url$path")
    rm -f "$conf" "$out.body"
    echo "\$ curl -X $method $path  # as $who, key $key"
    echo "${timed%% *} (${timed##* } s) $(cat "$out")"
    cp "$out" "$base/out/said"
    rm -f "$out"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }

big=123456789012345678901234567890
place() { printf '{"label":"%s","total":"%s","due":1700000000000}' "$1" "$2"; }

# ---- the author's tool: the marked part, by the production generator ----
rustc --edition 2024 -o "$base/fill" -L "dependency=$deps" --extern "temper_check=$built/libtemper_check.rlib" \
    --extern "temper_ir=$built/libtemper_ir.rlib" "$root/checks/authoring-pilot/fill.rs" || exit 1
"$base/fill" "$authored" "$spec" "$base/out/read" || exit 1
echo "\$ fill docs/first-run/orders.qnt  # the loader read: $(cat "$base/out/read")"

# ---- a first life, with no app: a tenant, its issuer and two apps, whose ids a node must be told ----
start_node
wait_for_life 1
call platform POST /tenants '{}'
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill -9 "$pid"; exit 1; }
call platform POST "/tenants/$tenant/issuers" "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}"
call ann POST /apps '{"readable_name":"orders"}'
a=$(said app)
call ann POST /apps '{"readable_name":"orders too"}'
b=$(said app)
width() { printf '%32s' "$1" | tr ' ' 0; }
prefix_a="t$(width "$tenant")-a$(width "$a")-" prefix_b="t$(width "$tenant")-a$(width "$b")-"

# ---- admission, a program of its own, writing to each app's own store ----
for prefix in "$prefix_a" "$prefix_b"; do
    echo "\$ temper-admission --bundle orders.qnt --store stores/$prefix"
    PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$base/stores/$prefix" | sed "s#$base/##g" | tee "$base/out/admission"
done
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || exit 1

# ---- the node serves what it is started with, so it starts again, told of both ----
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
serving=(--app "$prefix_a" "$hash" "$base/stores/$prefix_a/$hash" --app "$prefix_b" "$hash" "$base/stores/$prefix_b/$hash")
start_node "${serving[@]}"
wait_for_life 2
# The platform gives ann the app's `owner` role, as UniKon's control plane gives each installer, through the platform's
# grant route, which the library's built-in statements permit. On a node told of the app with --app, the version it
# loaded decides who may propose, and lets an owner (decision 193 (c), B1 read as (b)).
call platform POST "/tenants/$tenant/apps/$a/grants" "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}"
call platform POST "/tenants/$tenant/apps/$b/grants" "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}"
# The bundle's bytes as admission read them, since its hash is over them.
call ann POST "/apps/$a/bundles" "@$spec"
call ann POST "/apps/$b/bundles" "@$spec"

echo "---- a create that names no id, and what its receipt says ----"
call ann POST "/apps/$a/tdata/Order/App.place" "$(place first "$big")" first-order
order=$(said id)
[ -n "$order" ] || { echo "no id came back, so nothing more here would say anything"; kill -9 "$pid"; exit 1; }
call ann POST "/apps/$a/tdata/Order/App.place" "$(place first "$big")" first-order
call ann POST "/apps/$a/tdata/Order/App.place" "$(place "another body" "$big")" first-order
call bea POST "/apps/$a/tdata/Order/App.place" "$(place hers 7)" first-order
call ann POST "/apps/$a/tdata/Order/App.place" "$(place second 7)" second-order
call ann POST "/apps/$a/tdata/Order/App.adjust" '{"total":"1"}'
call ann POST "/apps/$a/tdata/Nothing/App.place" "$(place first 7)"
record="/apps/$a/tdata/Order('$order')"

echo "---- a kept text form, and sending back what a read gave ----"
call ann GET "$record"
given=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["fields"]["total"])' "$base/out/said")
call ann GET "$record?\$select=total"
call ann POST "$record/App.adjust" "{\"total\":\"$given\"}"
call ann POST "$record/App.adjust" "{\"total\":5}"
call ann GET "$record"
call ann GET "$record/\$history"
call ann GET "/apps/$a/openapi.json"
python3 -I - "$base/out/said" <<'PY'
import json, sys
doc = json.load(open(sys.argv[1]))
paths = doc["paths"]
print("openapi: paths of Order:", sorted(p for p in paths if "Order" in p))
schema = paths["/tdata/Order('{id}')/App.place"]["post"]["requestBody"]["content"]["application/json"]["schema"]
print("openapi: a move's total:", schema["properties"]["total"], "due:", schema["properties"]["due"])
row = paths["/tdata/Order('{id}')"]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
print("openapi: a read's total:", row["properties"]["total"])
print("openapi: the no-id path is a first move:", paths["/tdata/Order/App.place"]["x-temper-first-move"], "adjust has one:", "/tdata/Order/App.adjust" in paths)
PY
call ann GET "/apps/$a/\$metadata"
sed -n 's/.*\(<Action Name="place".*<\/Action>\)<Action Name="adjust".*/metadata: \1/p' "$base/out/said"

echo "---- what a refused caller hears, of a read and of a page ----"
call agent GET "$record"
call agent GET "$record/\$history"
call none GET "$record/\$history"

echo "---- a statement's name is its app's ----"
call agent POST "$record/App.pay" '{}'
call ann POST "/apps/$b/tdata/Order('in-b')/App.place" "$(place in-b 1)"
call agent POST "/apps/$b/tdata/Order('in-b')/App.pay" '{}'
call agent POST "$record/App.adjust" "{\"total\":\"42\"}"

echo "---- a unique value, with no id, and a race for one that waits ----"
call ann POST "/apps/$a/tdata/Customer/App.sign_up" '{"email":"one@first-run.invalid"}'
call ann POST "/apps/$a/tdata/Customer/App.sign_up" '{"email":"one@first-run.invalid"}'
racers=()
for i in 1 2 3 4; do
    call ann POST "/apps/$a/tdata/Customer('racer')/App.sign_up" '{"email":"race@first-run.invalid"}' "race-$i" >"$base/out/race-$i" &
    racers+=($!)
done
wait "${racers[@]}"
cat "$base"/out/race-*
call ann GET "/apps/$a/tdata/Customer('racer')"

echo "---- the node dies, and comes back on the same disk and bucket ----"
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
start_node "${serving[@]}"
wait_for_life 3
call ann GET "$record"
call ann POST "/apps/$a/tdata/Order/App.place" "$(place first "$big")" first-order
call ann GET "$record/\$history"
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys"/curl.*
echo "---- node log ----"
sed "s#$base/##g" "$base/out/node.log"
