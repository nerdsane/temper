#!/bin/bash
# What docs/used-as-a-user/wire-node-a.md ran: docs/used-as-a-user/wire-node-a.sh <run directory> <bucket endpoint>
# <bucket name> <file of the bucket's keys>. From a checkout with temper-serve and temper-admission built, as
# tools/first-run/run.sh says, in a bucket no earlier run used. Admission is asked of an app that hands a member's email to a
# authorizer not declared to carry personal data, and of the same app with that authorizer declared. Then a first move on a node whose
# disk takes no new actor fails, says what failed, and goes through under the same key once it can. A first move the app's
# policy refuses is policy-first's, and is here only to show what the bucket holds after it. Every key is made here, for
# this run, and nothing prints one.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4
built=${CARGO_TARGET_DIR:-$root/target}/debug
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
spec=$root/docs/first-run/spec.qnt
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
$token sign "$keys/site.pem" k1 "$site" records subject-ann first-run-agent >"$keys/agent.token"
{ read -r access; read -r secret; } <"$bucket_keys"
printf 'user = "%s:%s"\naws-sigv4 = "aws:amz:us-east-1:s3"\n' "$access" "$secret" >"$keys/bucket.conf"
umask 022

start_node() {
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$bucket_keys" --node 1 --data "$base/data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" "$@" >>"$base/out/node.log" 2>&1 &
    pid=$!
    echo "\$ temper-serve --listen :$port --bucket $bucket  # pid $pid"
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
call() { # <who> <method> <path> [file holding the body] [idempotency key]
    local who=$1 method=$2 path=$3 body=${4:-} key=${5:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: ${key:-refusals-$n}" --data-binary "@${body:-/dev/null}")
    fi
    code=$(curl -sS --max-time 120 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }
# What the bucket holds of this actor, by a listing of its own, as anyone who runs the bucket reads it.
in_the_bucket() {
    curl -sS --config "$keys/bucket.conf" "$endpoint/$bucket?list-type=2&prefix=actors/$1" | grep -o '<Key>' | wc -l
}

echo "---- admission, of a personal value by an authorizer not declared to carry it"
# An author's tool writes the marked part with the production generator before a bundle is proposed. The one on main is the
# authoring pilot's, checks/authoring-pilot/fill.rs, built here against this checkout's own build.
rustc --edition 2024 -o "$base/fill" -L "dependency=$built/deps" \
    --extern "temper_check=$built/libtemper_check.rlib" --extern "temper_ir=$built/libtemper_ir.rlib" \
    "$root/checks/authoring-pilot/fill.rs" || { echo "the author's tool did not build"; exit 1; }
for declared in false true; do
    sed "s/may_carry_personal_data: false/may_carry_personal_data: $declared/" "$root/docs/used-as-a-user/wire-node-a.qnt" \
        >"$base/members-$declared.authored.qnt"
    echo "\$ fill members-$declared.authored.qnt members-$declared.qnt  # may_carry_personal_data: $declared"
    "$base/fill" "$base/members-$declared.authored.qnt" "$base/members-$declared.qnt" "$base/members-$declared.read"
    echo "exit $? $(cat "$base/members-$declared.read" 2>/dev/null)"
    echo "\$ temper-admission --bundle members-$declared.qnt --store <a store of its own>"
    PATH=$tools "$built/temper-admission" --bundle "$base/members-$declared.qnt" --store "$base/stores/members-$declared"
    echo "exit $?"
done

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
echo "\$ temper-admission --bundle docs/first-run/spec.qnt --store $store"
PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$store" | tee "$base/out/admission"
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || { kill -9 "$pid"; exit 1; }
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
start_node --app "$prefix" "$hash" "$store/$hash"
wait_for_life 2
call ann POST "/apps/$app/bundles" "$spec"

echo "---- a first move the policy refuses"
record="/apps/$app/tdata/Note('refused-first')"
echo "actors in the bucket under Note-refused-first before: $(in_the_bucket "${prefix}Note-refused-first")"
call agent POST "$record/App.write" "$(body '{"says":"an agent may not"}')"
echo "actors in the bucket under Note-refused-first after: $(in_the_bucket "${prefix}Note-refused-first")"
call ann POST "$record/App.write" "$(body '{"says":"a person may, on the same name"}')"
call ann GET "$record"
echo "actors in the bucket under Note-refused-first once a person wrote it: $(in_the_bucket "${prefix}Note-refused-first")"

echo "---- a first move whose node's disk takes no new actor"
record="/apps/$app/tdata/Note('on-a-closed-disk')"
actors=$(find "$base/data" -type d -name "${prefix}*" -printf '%h\n' | sort -u | head -n 1)
echo "\$ chmod a-w <where the node keeps its actors>"
chmod a-w "$actors"
call ann POST "$record/App.write" "$(body '{"says":"written once there was room"}')" same-key
echo "\$ chmod u+w <where the node keeps its actors>"
chmod u+w "$actors"
call ann POST "$record/App.write" "$(body '{"says":"written once there was room"}')" same-key
call ann GET "$record"

echo "---- a move on a note whose files the node can't write, after a restart"
record="/apps/$app/tdata/Note('refused-first')"
held=$(find "$base/data" -type d -name "${prefix}Note-refused-first" | head -n 1)
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
echo "\$ chmod -R a-w <the note's own directory>"
chmod -R a-w "$held"
start_node --app "$prefix" "$hash" "$store/$hash"
wait_for_life 3
call ann POST "$record/App.amend" "$(body '{"says":"amended on files it cannot write"}')" amend-key
echo "\$ chmod -R u+w <the note's own directory>"
chmod -R u+w "$held"
call ann POST "$record/App.amend" "$(body '{"says":"amended on files it cannot write"}')" amend-key
call ann GET "$record"

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf" "$keys/bucket.conf"
echo "---- node log"
uniq -c "$base/out/node.log" | cut -c1-260
