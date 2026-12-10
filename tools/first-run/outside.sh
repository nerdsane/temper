#!/bin/bash
# A run of outside effects on a production node: tools/first-run/outside.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys>
# From a checkout with temper-serve and temper-admission built, as tools/first-run/run.sh says.
# Bucket, admission and node are separate processes. A move asks an outside call, the node's own work carries it out through
# the egress adapter, and how it ended is the next move on the record. It asks example.com, the name kept for such examples, for its
# front page, and something there on a port that takes nothing. With OUTSIDE_ON_THIS_MACHINE set it asks nothing off this
# machine, which is what checks/44-serve-outside runs. With OUTSIDE_API_NAME set the node is told that name is this
# cluster's own API (--api-name), as checks/44-serve-own-api runs it with the name its loopback destination calls.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
built=${CARGO_TARGET_DIR:-$root/target}/debug
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4
# Admission's pinned tools, where a workspace keeps them, with the toolchain's own rustc and not what stands in for it.
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
spec=$root/docs/first-run/outside.qnt
port=${FIRST_RUN_PORT:-18090}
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
        --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" \
        ${OUTSIDE_API_NAME:+--api-name "$OUTSIDE_API_NAME"} "$@" >>"$base/out/node.log" 2>&1 &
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
        args=(-X POST -H "Idempotency-Key: outside-run-$n" --data-binary "@${body:-/dev/null}")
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
echo "\$ temper-admission --bundle docs/first-run/outside.qnt --store $store"
PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$store" | tee "$base/out/admission"
echo "exit ${PIPESTATUS[0]}"
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || { kill -9 "$pid"; exit 1; }

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
start_node --app "$prefix" "$hash" "$store/$hash"
wait_for_life 2
# The platform gives ann the app's `owner` role, as UniKon's control plane gives each installer, through the platform's
# grant route, which the library's built-in statements permit. On a node told of the app with --app, the version it
# loaded decides who may propose, and lets an owner (decision 193 (c), B1 read as (b)).
call platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
call ann POST "/apps/$app/bundles" "$spec"
failed=0

# The egress adapter refuses a name that answers on loopback, and that takes the record down its refused path.
inner="/apps/$app/tdata/Note('inner')"
call ann POST "$inner/App.write" "$(body '{"says":"goes to the egress adapter"}')"
call ann POST "$inner/App.tell_inside" "$(body '{}')"
phase_of "$inner" TellRefused || failed=1

if [ -n "${OUTSIDE_ON_THIS_MACHINE:-}" ]; then
    # What needs no far side: a node that dies with a call asked, and comes back to the same refusal. The egress adapter refuses a
    # loopback name inside the node, so no far side can be held back, and a read just before the kill lets the egress adapter's
    # refusal land first, every time (all 9 tries of 3 runs on ws-4). So the kill follows the ask at once, and a try
    # counts only when the refusal is plainly the next life's: by S-WORK-01 that life waits out the lost node's pending
    # effect, EFFECT_WAKE_AFTER (30 s) from the ask, so the refusal comes 25 s or more after the kill; the next life is
    # up within 15 s of the kill and its first read finds the record not yet refused, so a refusal the lost node
    # journaled, which shows within seconds of the next life, can't pass for it. A try short of any of these counts as
    # not placed. About 0.45 of tries place nothing (4 of 9 on ws-4), each in a few seconds, so up to twelve tries (all
    # twelve miss about once in 14,000 runs), then the step fails rather than pass without the recovery it names. Only
    # the try that placed the race prints its "reached TellRefused" line, which checks/44-serve-outside counts.
    lives=2 placed=
    for try in 1 2 3 4 5 6 7 8 9 10 11 12; do
        after="/apps/$app/tdata/Note('after$try')"
        call ann POST "$after/App.write" "$(body '{"says":"outlives its node"}')"
        call ann POST "$after/App.tell_inside" "$(body '{}')"
        echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
        killed=$SECONDS lives=$((lives + 1))
        start_node --app "$prefix" "$hash" "$store/$hash"
        wait_for_life "$lives"
        up=$((SECONDS - killed))
        call ann GET "$after"
        if [ "$code" != 200 ] || ! grep -q '"phase":"Open"' "$base/out/said"; then
            echo "try $try: the next life's first read did not find the record open, so not plainly the next life's: $code $(cat "$base/out/said")"
            continue
        fi
        reached=$(phase_of "$after" TellRefused) || { echo "$reached"; failed=1; placed=yes; break; }
        took=$((SECONDS - killed))
        if [ "$up" -lt 15 ] && [ "$took" -ge 25 ]; then
            echo "$reached"
            echo "the refusal came from the next life, $took s after the kill, which was up in $up s"
            placed=yes
            break
        fi
        echo "try $try: refused $took s after the kill, the next life up in $up s, so not plainly the next life's: $reached"
    done
    [ -n "$placed" ] || { echo "the race was not placed in 12 tries: no try's refusal was plainly the next life's"; failed=1; }
    echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
    rm -f "$keys/curl.conf"
    exit $failed
fi

# An answer from a far side that is up takes the record down its applied path.
far="/apps/$app/tdata/Note('far')"
call ann POST "$far/App.write" "$(body '{"says":"goes outside"}')"
call ann POST "$far/App.tell" "$(body '{}')"
phase_of "$far" Told || failed=1

# A far side that takes nothing holds a socket far past what its destination declares: three seconds, then unknown,
# which at most once makes final.
nowhere="/apps/$app/tdata/Note('nowhere')"
call ann POST "$nowhere/App.write" "$(body '{"says":"goes nowhere"}')"
call ann POST "$nowhere/App.tell_nowhere" "$(body '{}')"
phase_of "$nowhere" TellUnknown || failed=1
curl -sS --max-time 20 --config "$keys/curl.conf" "$url$nowhere" | sed 's/.*"created":\([0-9]*\).*"updated":\([0-9]*\).*/asked to ended, with the write: \1 to \2/'
echo

# The node dies as soon as a move that asks a call is answered, and what it had yet to do it does when it comes back.
after="/apps/$app/tdata/Note('after')"
call ann POST "$after/App.write" "$(body '{"says":"outlives its node"}')"
call ann POST "$after/App.tell" "$(body '{}')"
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
start_node --app "$prefix" "$hash" "$store/$hash"
wait_for_life 3
phase_of "$after" Told || failed=1

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf"
exit $failed
