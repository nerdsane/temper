#!/bin/bash
# An app with rules, as its author would take it to a running node: tools/first-run/with-rules.sh <authored spec> <run directory>
# From a checkout, on a machine with docker, the bucket's image and admission's pinned tools where a workspace keeps them.
# It starts its own bucket, the production temper-serve and temper-admission as separate processes, makes a tenant, an issuer
# and an app over HTTP, writes the spec's marked part with the production generator, and asks admission. What admission says
# is printed whichever way it goes. Only if it admits does the node start again told of the app, and the script then opens a
# Show and sells its seats over HTTP, one sale past what is left included. Every key is made here, for this run.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
authored=$1 base=$2
image=docker.io/chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0
target=${CARGO_TARGET_DIR:-$root/target}
built=$target/debug
# What the crates fill.rs links depend on: under the build directory a runner names (CARGO_BUILD_BUILD_DIR), where cargo
# keeps every crate's own output, and only each package asked for is copied up beside the target's debug directory.
deps=${CARGO_BUILD_BUILD_DIR:-${CARGO_TARGET_DIR:-$root/target}}/debug/deps
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores" "$base/bucket" "$base/secrets"
keys=$base/keys out=$base/out
chmod 700 "$keys" "$base/secrets"
cargo build -q --locked -p temper-serve -p temper-admission -p temper-check -p temper-ir -p temper-sim || exit 2
rustc --edition 2024 -o "$out/fill" -L "dependency=$deps" --extern "temper_check=$built/libtemper_check.rlib" \
    --extern "temper_ir=$built/libtemper_ir.rlib" "$root/checks/authoring-pilot/fill.rs" || exit 2

# ---- the bucket, a tool outside the repo, in docker on loopback ----
bucket=with-rules-$$
(umask 077
    { openssl rand -hex 12; openssl rand -hex 24; } >"$base/secrets/keys"
    { read -r access; read -r secret; } <"$base/secrets/keys"
    printf '{"identities":[{"name":"run","credentials":[{"accessKey":"%s","secretKey":"%s"}],"actions":["Admin","Read","Write","List"]}]}' \
        "$access" "$secret" >"$base/secrets/s3.json"
    printf 'user = "%s:%s"\naws-sigv4 = "aws:amz:us-east-1:s3"\n' "$access" "$secret" >"$base/secrets/curl.conf")
# The bucket's port and the node's, below the ephemeral range, free, and not the same (free-ports.py beside this). The
# node's messaging takes a port of the kernel's choosing (:0).
read -r s3port port < <(python3 -I "$root/tools/first-run/free-ports.py" 1 1)
[ -n "${port:-}" ] || { echo "with-rules: no ports here are free"; exit 2; }
docker run -d --name "$bucket" --user "$(id -u):$(id -g)" -p "127.0.0.1:$s3port:8333" -v "$base/bucket:/data" \
    -v "$base/secrets/s3.json:/s3.json:ro" "$image" server -dir=/data -s3 -s3.config=/s3.json -s3.port=8333 \
    -volume.max=20 -master.volumeSizeLimitMB=128 >/dev/null || { echo "the bucket did not start"; exit 2; }
trap 'docker rm -f "$bucket" >/dev/null 2>&1' EXIT
endpoint=http://127.0.0.1:$s3port
s3() { curl -s --config "$base/secrets/curl.conf" -o /dev/null -w '%{http_code}' "$@"; }
echo ready >"$out/ready"
for _ in $(seq 1 60); do
    s3 -X PUT "$endpoint/run" >/dev/null
    [ "$(s3 -T "$out/ready" "$endpoint/run/ready")" = 200 ] && break
    sleep 1
done
[ "$(s3 -X DELETE "$endpoint/run/ready")" = 204 ] || { echo "the bucket did not come up"; exit 2; }

# ---- keys for this run ----
umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
operator=https://operator.with-rules.invalid/ site=https://site.with-rules.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ann >"$keys/ann.token"
umask 022

url=http://127.0.0.1:$port
pid=
start_node() {
    [ -s "$keys/node.pem" ] || "$root/tools/first-run/node-keys.sh" "$keys"
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket run \
        --bucket-keys "$base/secrets/keys" --node 1 --data "$base/data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --messaging :0 --node-authority "$keys/node-authority.pem" --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" \
        "$@" >>"$out/node.log" 2>&1 &
    pid=$!
    echo "\$ temper-serve --listen :$port ... $*  # pid $pid"
}
# A start can stop on its bucket probe though the bucket answered (docs/DST-FINDINGS.md, 62, open), so a start that stops
# that way is tried again, up to five times in all, and each try is said. Anything else ends the run.
lives=0
up() { # <arguments for the node>
    for try in 1 2 3 4 5; do
        start_node "$@"
        for _ in $(seq 1 900); do
            [ "$(grep -c 'listening on' "$out/node.log")" -gt "$lives" ] && { lives=$((lives + 1)); return 0; }
            kill -0 "$pid" 2>/dev/null || break
            sleep 0.2
        done
        if kill -0 "$pid" 2>/dev/null; then echo "the node did not come up"; exit 1; fi
        ended=$(grep -E '^node: [^ ]+ \+[0-9]+\.[0-9]{3}s stopped' "$out/node.log" | tail -n 1)
        echo "start $try ended: $ended"
        case "$ended" in *"conditional-write probe failed"*) ;; *) tail -n 20 "$out/node.log"; exit 1 ;; esac
    done
    echo "the node did not start in five tries"; exit 1
}
n=0
call() { # <who> <method> <path> [file holding the body]
    local who=$1 method=$2 path=$3 body=${4:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$conf"
    [ "$method" = POST ] && args=(-X POST -H "Idempotency-Key: with-rules-$n" --data-binary "@${body:-/dev/null}")
    code=$(curl -sS --max-time 120 --config "$conf" -o "$out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cat "$out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$out/said"; }
body() { printf '%s' "$1" >"$out/body"; echo "$out/body"; }
width() { printf '%32s' "$1" | tr ' ' 0; }

# ---- a first life: a tenant, its issuer and an app ----
up
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
call ann POST /apps "$(body '{"readable_name":"shows"}')"
app=$(said app)
[ -n "$app" ] || { echo "no app"; kill -9 "$pid"; exit 1; }
prefix="t$(width "$tenant")-a$(width "$app")-"

# ---- the author's tool writes the marked part; admission, a program of its own, judges it ----
echo "\$ fill $authored spec.qnt"
"$out/fill" "$authored" "$base/spec.qnt" "$out/read"; echo "exit $? $(cat "$out/read")"
store=$base/stores/$prefix
echo "\$ temper-admission --bundle spec.qnt --store $store"
PATH=$tools "$built/temper-admission" --bundle "$base/spec.qnt" --store "$store" | tee "$out/admission"
echo "exit ${PIPESTATUS[0]}"
find "$store" -name '*.verdict' -exec grep -hE '^(rule|bound|step-not-run|refused) ' {} + 2>/dev/null
hash=$(sed -n 's/^admission: \(admitted\|refused\) \([0-9a-f]*\):.*/\2/p' "$out/admission")
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null

# ---- the node again, told of the app and its verdicts, which it loads only if one admits ----
up --app "$prefix" "$hash" "$store/$hash"
grep -h 'verdict' "$out/node.log" | tail -n 3
show="/apps/$app/tdata/Show('gala')"
# The platform gives ann the app's `owner` role, as UniKon's control plane gives each installer, through the platform's
# grant route, which the library's built-in statements permit. On a node told of the app with --app, the version it
# loaded decides who may propose, and lets an owner (decision 193 (c), B1 read as (b)).
call platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
call ann POST "/apps/$app/bundles" "$base/spec.qnt"
call ann POST "$show/App.open" "$(body '{"capacity":3}')"
call ann POST "$show/App.sell" "$(body '{"seats":2}')"
call ann POST "$show/App.sell" "$(body '{"seats":2}')"
call ann POST "$show/App.sell" "$(body '{"seats":1}')"
call ann GET "$show"
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf"
