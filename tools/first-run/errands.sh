#!/bin/bash
# What a handler sends, on a running node: tools/first-run/errands.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys>
# From a checkout with temper-serve and temper-admission built, as tools/first-run/run.sh says. Bucket, admission and node are
# separate processes. An errand's first move sends a desk a message, which only the node's Messaging can carry, and the message's
# end comes back as the errand's next move. A desk's first move arms a timer, which comes due with its actor gone. All of it is
# then done again across a kill -9, on the same disk and bucket. Nothing here reads a log: what it says came of it is what a caller
# reads back over HTTP. Every key is made here, for this run, and nothing prints one.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4
built=${CARGO_TARGET_DIR:-$root/target}/debug
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
spec=$root/docs/first-run/errands.qnt
port=${FIRST_RUN_PORT:-18070}
node_port=$((port + 1))
url=http://127.0.0.1:$port
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores"
ulimit -n "$(ulimit -Hn)"
keys=$base/keys
chmod 700 "$keys"
pid=

# ---- what is made for this run ----
umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
operator=https://operator.first-run.invalid/ site=https://site.first-run.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ann >"$keys/ann.token"
# A node's certificate, under an authority made for this run, as an operator's CA would give it (S-CLUSTER-01).
"$root/tools/first-run/node-keys.sh" "$keys"
umask 022

# ---- the node, as its own process, and what runs it: a node that finds its bucket too slow stops, for this to start it again ----
serving=()
start_node() {
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$bucket_keys" --node 1 --data "$base/data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --messaging ":$node_port" --node-authority "$keys/node-authority.pem" \
        --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" "${serving[@]}" >>"$base/out/node.log" 2>&1 &
    pid=$!
    echo "\$ temper-serve --listen :$port --messaging :$node_port --bucket $bucket ${serving[*]}  # pid $pid"
}
listening() { grep -c 'listening on' "$base/out/node.log" 2>/dev/null || true; }
new_life() {
    local before
    before=$(listening)
    start_node
    for _ in $(seq 1 900); do
        [ "$(listening)" -gt "${before:-0}" ] && return 0
        kill -0 "$pid" 2>/dev/null || { echo "the node stopped as it started: $(tail -n 1 "$base/out/node.log")"; start_node; }
        sleep 0.2
    done
    echo "the node did not come up"; exit 1
}
still_up() {
    kill -0 "$pid" 2>/dev/null && return 0
    echo "the node had stopped: $(grep -E '^node: [^ ]+ \+[0-9]+\.[0-9]{3}s stopped' "$base/out/node.log" | tail -n 1)"
    new_life
}
n=0
call() { # <who> <method> <path> [file holding the body]
    local who=$1 method=$2 path=$3 body=${4:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    still_up
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: errands-$n" --data-binary "@${body:-/dev/null}")
    fi
    code=$(curl -sS --max-time 120 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }
# Reads a record until it holds this, or says what it holds after two minutes.
until_it_holds() { # <path> <what it holds>
    local tries
    for tries in $(seq 1 240); do
        call ann GET "$1" >"$base/out/read"
        grep -q "$2" "$base/out/said" && { cat "$base/out/read"; return 0; }
        sleep 0.5
    done
    cat "$base/out/read"
    echo "never held $2"
    return 1
}

# ---- a first life, with no app: a tenant, an issuer, and an app, whose ids a node must be told ----
new_life
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill -9 "$pid"; exit 1; }
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
call ann POST /apps "$(body '{"readable_name":"errands"}')"
app=$(said app)
[ -n "$app" ] || { echo "no app"; kill -9 "$pid"; exit 1; }
width() { printf '%32s' "$1" | tr ' ' 0; }
prefix="t$(width "$tenant")-a$(width "$app")-"

# ---- admission, a program of its own, writing to the app's own store ----
store=$base/stores/$prefix
echo "\$ temper-admission --bundle docs/first-run/errands.qnt --store $store"
PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$store" | tee "$base/out/admission"
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || { kill -9 "$pid"; exit 1; }

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
serving=(--app "$prefix" "$hash" "$store/$hash")
new_life
# The platform gives ann the app's `owner` role, as UniKon's control plane gives each installer, through the platform's
# grant route, which the library's built-in statements permit. On a node told of the app with --app, the version it
# loaded decides who may propose, and lets an owner (decision 193 (c), B1 read as (b)).
call platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
call ann POST "/apps/$app/bundles" "$spec"

# ---- a message between two actors, and its end coming back ----
desk="/apps/$app/tdata/Desk('front')"
call ann POST "$desk/App.open_desk" "$(body '{}')"
call ann POST "/apps/$app/tdata/Errand('first')/App.send" "$(body '{"desk":"front"}')"
until_it_holds "/apps/$app/tdata/Errand('first')" '"status":"Landed"'
call ann GET "$desk"
# Only a message moves a desk's count, and a person's own ask of that move is refused.
call ann POST "$desk/App.take" "$(body '{"from":"a person"}')"

# ---- sent, and the node dies at once: a later life carries it, from the commit ----
call ann POST "/apps/$app/tdata/Errand('second')/App.send" "$(body '{"desk":"front"}')"
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
new_life
until_it_holds "/apps/$app/tdata/Errand('second')" '"status":"Landed"'
until_it_holds "$desk" '"taken":2'
# A desk's timer came due with its actor gone or back, and only the node's own wake-up can have moved it.
until_it_holds "$desk" '"tidied":true'

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf"
