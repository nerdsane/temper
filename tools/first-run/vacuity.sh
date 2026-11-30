#!/bin/bash
# Admission's last step over HTTP between processes: tools/first-run/vacuity.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys>
# From a checkout with temper-serve, temper-admission and temper-seeds built, as tools/first-run/run.sh is run, in a bucket no
# earlier run used. A person makes three apps and proposes each a bundle from checks/vacuity-and-seeds/: a lamp one move of which
# no state enables, a lamp whose rule reads only a field no move changes, and a lamp every move of which some state enables.
# Admission, a program of its own, judges each into its app's store, the seed program on its search path, and each proposal
# over HTTP to the one running node says what admission said.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4
built=${CARGO_TARGET_DIR:-$root/target}/debug
# What the crates fill.rs links depend on: under the build directory a runner names (CARGO_BUILD_BUILD_DIR), where cargo
# keeps every crate's own output, and only each package asked for is copied up beside the target's debug directory.
deps=${CARGO_BUILD_BUILD_DIR:-${CARGO_TARGET_DIR:-$root/target}}/debug/deps
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
port=${FIRST_RUN_PORT:-18081}
url=http://127.0.0.1:$port
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores" "$base/specs"
ulimit -n "$(ulimit -Hn)"
keys=$base/keys
chmod 700 "$keys"
pid=

# ---- each bundle's marked part, written by the production generator, as an author's tool writes it ----
rustc --edition 2024 -o "$base/fill" -L "dependency=$deps" \
    --extern "temper_check=$built/libtemper_check.rlib" --extern "temper_ir=$built/libtemper_ir.rlib" \
    "$root/checks/authoring-pilot/fill.rs" || exit 1
for name in dead-action unaffected-rule domain-inputs lamp; do
    "$base/fill" "$root/checks/vacuity-and-seeds/$name.qnt" "$base/specs/$name.qnt" "$base/specs/$name.read" || exit 1
done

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
        --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" --stores "$base/stores" "$@" \
        >>"$base/out/node.log" 2>&1 &
    pid=$!
    echo "\$ temper-serve --listen :$port --bucket $bucket --data $base/data --stores $base/stores $*  # pid $pid"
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
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: vacuity-$n" --data-binary "@${body:-/dev/null}")
    fi
    code=$(curl -sS --max-time 300 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }
width() { printf '%32s' "$1" | tr ' ' 0; }

start_node
wait_for_life 1
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill -9 "$pid"; exit 1; }
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
declare -A app_of
for name in dead-action unaffected-rule lamp; do
    call ann POST /apps "$(body "{\"readable_name\":\"$name\"}")"
    app=$(said app)
    [ -n "$app" ] || { echo "no app for $name"; kill -9 "$pid"; exit 1; }
    app_of[$name]=$app
    prefix="t$(width "$tenant")-a$(width "$app")-"
    store=$base/stores/$prefix
    echo "\$ temper-admission --bundle $name.qnt --store $store"
    PATH=$tools "$built/temper-admission" --bundle "$base/specs/$name.qnt" --store "$store" | tee "$base/out/admission-$name"
    echo "exit ${PIPESTATUS[0]}"
done

for name in dead-action unaffected-rule lamp; do
    call ann POST "/apps/${app_of[$name]}/bundles" "$base/specs/$name.qnt"
done
call ann POST "/apps/${app_of[lamp]}/tdata/Lamp('hall')/App.fit" "$(body '{"level":3}')"
call ann POST "/apps/${app_of[lamp]}/tdata/Lamp('hall')/App.switch_on" "$(body '{}')"
call ann GET "/apps/${app_of[lamp]}/tdata/Lamp('hall')"
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
