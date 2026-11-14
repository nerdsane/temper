#!/bin/bash
# A WASM module built from Rust, through admission to a running node: tools/first-run/wasm.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys> <the bundle writer> <the pinned module compiler's directory>
# The sample app docs/first-run/modules/doubles.qnt names one module, docs/first-run/modules/doubles.rs. Admission, its own
# process, proves it with Verus, builds it with the pinned rustc, has the stand-in reviewer pass it (decision 115: it passes
# only temper-v2's own samples, and says so in the verdict), compiles it with the pinned module compiler and journals a
# verdict naming that artefact's hash. A running node loads exactly that, and a move's module answers over HTTP.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
built=${CARGO_TARGET_DIR:-$root/target}/debug
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4 write_bundle=$5 pinned=$6
# Admission's pinned tools, where a workspace keeps them, with the toolchain's own rustc, Verus's own directory, the
# pinned module compiler, and the seed program built beside admission from this tree.
tools=$pinned:${TEMPER_V2_SOLVERS:-$HOME/opt/solvers}:$(dirname "$(rustup which rustc)"):$(dirname "$(readlink -f "$(command -v verus)")"):$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
port=${FIRST_RUN_PORT:-18097}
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
        args=(-X POST -H "Idempotency-Key: wasm-run-$n" --data-binary "@${body:-/dev/null}")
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
bundle=$base/out/bundle
echo "\$ write the bundle: docs/first-run/modules/doubles.qnt and doubles.rs"
"$write_bundle" "$root/docs/first-run/modules/doubles.qnt" "$bundle" "$root/docs/first-run/modules/doubles.rs" || { kill -9 "$pid"; exit 1; }
echo "\$ temper-admission --bundle $bundle --store $store"
PATH=$tools "$built/temper-admission" --bundle "$bundle" --store "$store" | tee "$base/out/admission"
echo "exit ${PIPESTATUS[0]}"
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || { kill -9 "$pid"; exit 1; }
echo "\$ the verdict's module lines and review"
grep -E '^(module|review-answer|step-not-run) |^bound seeds: seed ' "$store/$hash"/*.verdict

serving=(--app "$prefix" "$hash" "$store/$hash")
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
start_node "${serving[@]}"
wait_for_life 2
# The platform gives ann the app's `owner` role, as UniKon's control plane gives each installer, through the platform's
# grant route, which the library's built-in statements permit. On a node told of the app with --app, the version it
# loaded decides who may propose, and lets an owner (decision 193 (c), B1 read as (b)).
call platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
call ann POST "/apps/$app/bundles" "$bundle"
failed=0

# The module answers, and its answer is the record's next move.
answered="/apps/$app/tdata/Order('answered')"
call ann POST "$answered/App.ask" "$(body '{"amount":21}')"
phase_of "$answered" Answered || failed=1
grep -q '"answer":42' "$base/out/said" || { echo "the record does not hold what the module answered"; failed=1; }

# Past what it answers, it answers nothing, and nothing moves.
silent="/apps/$app/tdata/Order('silent')"
call ann POST "$silent/App.ask" "$(body '{"amount":5000000}')"
sleep 3
call ann GET "$silent"

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf"
exit $failed
