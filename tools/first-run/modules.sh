#!/bin/bash
# A production node runs a module, under a STAND-IN verdict: tools/first-run/modules.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys> <the program that writes the verdict>
# Admission refuses a bundle naming a module until it has a module step, so no admission verdict can name an artefact yet,
# and this is not a run of an app from end to end: `checks/serve-modules/stand_in.rs` writes the verdict and says so in it.
# The node, its bucket and what is compiled are the production ones. A move asks a module, the node's own work runs it
# through the production host, and how it ended is the next move on the record, over HTTP. Then its node dies with a call
# asked, and another app's artefact has a changed byte.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
built=${CARGO_TARGET_DIR:-$root/target}/debug
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4 stand_in=$5
token="python3 -I $root/tools/first-run/token.py"
port=${FIRST_RUN_PORT:-18095}
url=http://127.0.0.1:$port
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores"
# A node holds files open for each actor, and a shell's default of 1,024 is past about 75 actors.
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
"$root/tools/first-run/node-keys.sh" "$keys"
umask 022

start_node() {
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$bucket_keys" --node 1 --data "$base/data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --messaging ":$((port + 1))" --node-authority "$keys/node-authority.pem" \
        --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" "$@" >>"$base/out/node.log" 2>&1 &
    pid=$!
    echo "\$ temper-serve --listen :$port --bucket-endpoint $endpoint --bucket $bucket --data $base/data $*  # pid $pid"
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
call() { # <who> <method> <path> [file holding the body]
    local who=$1 method=$2 path=$3 body=${4:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    { [ "$who" = none ] || printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")"; } >"$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: modules-run-$n" --data-binary "@${body:-/dev/null}")
    fi
    code=$(curl -sS --max-time 120 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }
# The record until its phase is this, or a minute.
phase_of() { # <record path> <phase>
    for _ in $(seq 1 120); do
        { printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/ann.token")"; } >"$keys/curl.conf"
        curl -sS --max-time 20 --config "$keys/curl.conf" -o "$base/out/said" "$url$1"
        grep -q "$2" "$base/out/said" && { echo "reached $2: $(cat "$base/out/said")"; return 0; }
        sleep 0.5
    done
    echo "NOT reached $2: $(cat "$base/out/said")"
    return 1
}

start_node
wait_for_life 1
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill -9 "$pid"; exit 1; }
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
call ann POST /apps "$(body '{"readable_name":"notes"}')"
app=$(said app)
[ -n "$app" ] || { echo "no app"; kill -9 "$pid"; exit 1; }
width() { printf '%32s' "$1" | tr ' ' 0; }
prefix="t$(width "$tenant")-a$(width "$app")-"

store=$base/stores/$prefix
mkdir -p "$store"
echo "\$ stand_in $store  # a stand-in for admission"
hash=$("$stand_in" "$store") || { kill -9 "$pid"; exit 1; }
echo "$hash"

# A second app of the same tenant, whose one artefact has a byte changed under the hash its verdict names.
call ann POST /apps "$(body '{"readable_name":"tampered"}')"
tampered=$(said app)
tampered_prefix="t$(width "$tenant")-a$(width "$tampered")-"
tampered_store=$base/stores/$tampered_prefix
mkdir -p "$tampered_store"
"$stand_in" "$tampered_store" >/dev/null || { kill -9 "$pid"; exit 1; }
for file in "$tampered_store/$hash"/*.artefact; do
    python3 -I -c 'import sys; p=sys.argv[1]; s=open(p).read(); i=len(s)//2; open(p,"w").write(s[:i]+("0" if s[i]!="0" else "1")+s[i+1:])' "$file"
done

serving=(--app "$prefix" "$hash" "$store/$hash" --app "$tampered_prefix" "$hash" "$tampered_store/$hash")
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
start_node "${serving[@]}"
wait_for_life 2
# The platform gives ann the app's `owner` role, as UniKon's control plane gives each installer, through the platform's
# grant route, which the library's built-in statements permit. On a node told of the app with --app, the version it
# loaded decides who may propose, and lets an owner (decision 193 (c), B1 read as (b)).
call platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
call ann POST "/apps/$app/bundles" "$store/bundle"
failed=0

# A module answers, and its answer is the record's next move.
answered="/apps/$app/tdata/Order('answered')"
call ann POST "$answered/App.ask_doubles" "$(body '{"amount":21}')"
phase_of "$answered" Answered || failed=1
grep -q '"answer":42' "$base/out/said" || { echo "the record does not hold what the module answered"; failed=1; }

# A module that traps, and one only the instruction limit stops, each take the failed path.
trapped="/apps/$app/tdata/Order('trapped')"
call ann POST "$trapped/App.ask_traps" "$(body '{"amount":1}')"
phase_of "$trapped" Failed || failed=1
looped="/apps/$app/tdata/Order('looped')"
call ann POST "$looped/App.ask_loops" "$(body '{"amount":1}')"
phase_of "$looped" Failed || failed=1

# The node dies as soon as a move that asks a call is answered, and what it had yet to do it does when it comes back.
after="/apps/$app/tdata/Order('after')"
call ann POST "$after/App.ask_doubles" "$(body '{"amount":4}')"
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
start_node "${serving[@]}"
wait_for_life 3
phase_of "$after" Answered || failed=1
grep -q '"answer":8' "$base/out/said" || { echo "the record does not hold what the module answered after a kill"; failed=1; }

# What a verdict did not name loads nothing, and that app's moves fail alone.
grep -q "holds no sound artefact of module doubles, so it serves $tampered_prefix nothing" "$base/out/node.log" ||
    { echo "the node took an artefact its verdict did not name"; failed=1; }
call ann POST "/apps/$tampered/tdata/Order('never')/App.ask_doubles" "$(body '{"amount":1}')"
[ "$code" -ge 400 ] || { echo "an app whose artefact was refused took a move"; failed=1; }

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf"
exit $failed
