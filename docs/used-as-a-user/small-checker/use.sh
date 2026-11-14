#!/bin/bash
# The small checker's first user: bash docs/used-as-a-user/small-checker/use.sh [run directory]
# From the root of a checkout, on a machine with docker, the bucket's image and admission's pinned tools where a
# workspace keeps them. As tools/first-run/run.sh and with-rules.sh do: its own bucket, the production temper-serve
# with --stores and no app, a tenant, an issuer and three apps over HTTP, each app's marked part written by the
# production generator, the production temper-admission on each into that app's own store while the node runs, then
# each owner's deploy, and moves over HTTP.
# Every key is made here, for this run, and nothing prints one.
set -u
root=$(pwd)
here=$root/docs/used-as-a-user/small-checker
base=${1:-$HOME/user-small-checker/run-$(date -u +%H%M%S)}
image=docker.io/chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0
target=${CARGO_TARGET_DIR:-$root/target}
built=$target/debug
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores" "$base/bucket" "$base/secrets"
keys=$base/keys out=$base/out
chmod 700 "$keys" "$base/secrets"
ulimit -n "$(ulimit -Hn)"
git log --oneline -1
echo "run directory $base, on $(hostname), load $(cut -d' ' -f1-3 /proc/loadavg) on $(nproc) threads"
cargo build -q --locked -p temper-serve -p temper-admission -p temper-check -p temper-ir -p temper-sim || exit 2
rustc --edition 2024 -o "$out/fill" -L "dependency=$built/deps" --extern "temper_check=$built/libtemper_check.rlib" \
    --extern "temper_ir=$built/libtemper_ir.rlib" "$root/checks/authoring-pilot/fill.rs" || exit 2

# ---- the bucket, a tool outside the repo, in docker on loopback ----
bucket=small-checker-$$
(umask 077
    { openssl rand -hex 12; openssl rand -hex 24; } >"$base/secrets/keys"
    { read -r access; read -r secret; } <"$base/secrets/keys"
    printf '{"identities":[{"name":"run","credentials":[{"accessKey":"%s","secretKey":"%s"}],"actions":["Admin","Read","Write","List"]}]}' \
        "$access" "$secret" >"$base/secrets/s3.json"
    printf 'user = "%s:%s"\naws-sigv4 = "aws:amz:us-east-1:s3"\n' "$access" "$secret" >"$base/secrets/curl.conf")
s3port=$((20000 + RANDOM % 20000))
docker run -d --name "$bucket" --user "$(id -u):$(id -g)" -p "127.0.0.1:$s3port:8333" -v "$base/bucket:/data" \
    -v "$base/secrets/s3.json:/s3.json:ro" "$image" server -dir=/data -s3 -s3.config=/s3.json -s3.port=8333 \
    -volume.max=20 -master.volumeSizeLimitMB=128 >/dev/null || { echo "the bucket did not start"; exit 2; }
pid=
trap '[ -n "$pid" ] && kill -9 "$pid" 2>/dev/null; docker rm -f "$bucket" >/dev/null 2>&1' EXIT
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
operator=https://operator.small-checker.invalid/ site=https://site.small-checker.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ann >"$keys/ann.token"
umask 022

port=$((40000 + RANDOM % 20000))
url=http://127.0.0.1:$port
start_node() {
    [ -s "$keys/node.pem" ] || "$root/tools/first-run/node-keys.sh" "$keys"
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket run \
        --bucket-keys "$base/secrets/keys" --node 1 --data "$base/data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --messaging :0 --node-authority "$keys/node-authority.pem" \
        --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" --stores "$base/stores" "$@" >>"$out/node.log" 2>&1 &
    pid=$!
    echo "\$ temper-serve --listen :$port ... --stores $base/stores $*  # pid $pid"
}
# A start can stop on its bucket probe though the bucket answered (docs/DST-FINDINGS.md, 62), so a start that stops that
# way is tried again, up to five times in all, and each try is said. Anything else ends the run.
lives=0
up() {
    for try in 1 2 3 4 5; do
        start_node "$@"
        for _ in $(seq 1 900); do
            [ "$(grep -c 'listening on' "$out/node.log")" -gt "$lives" ] && { lives=$((lives + 1)); return 0; }
            kill -0 "$pid" 2>/dev/null || break
            sleep 0.2
        done
        if kill -0 "$pid" 2>/dev/null; then echo "the node did not come up"; exit 1; fi
        ended=$(grep 'node: stopped' "$out/node.log" | tail -n 1)
        echo "start $try ended: $ended"
        case "$ended" in *"conditional-write probe failed"*) ;; *) tail -n 20 "$out/node.log"; exit 1 ;; esac
    done
    echo "the node did not start in five tries"; exit 1
}
n=0 quiet=
call() { # <who> <method> <path> [file holding the body]
    local who=$1 method=$2 path=$3 body=${4:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$conf"
    [ "$method" = POST ] && args=(-X POST -H "Idempotency-Key: small-checker-$n" --data-binary "@${body:-/dev/null}")
    code=$(curl -sS --max-time 120 --config "$conf" -o "$out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    [ -n "$quiet" ] && return 0
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cat "$out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$out/said"; }
body() { printf '%s' "$1" >"$out/body"; echo "$out/body"; }
width() { printf '%32s' "$1" | tr ' ' 0; }

# ---- the node, with no app; a tenant, its issuer and three apps ----
up
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
declare -A app hash
for name in gauge gauge-false gauge-pair gauge-mod gauge-div; do
    call ann POST /apps "$(body "{\"readable_name\":\"$name\"}")"
    app[$name]=$(said app)
    [ -n "${app[$name]}" ] || { echo "no app"; exit 1; }
done

# ---- each app: the author's tool writes its marked part, and admission, a program of its own, judges it ----
for name in gauge gauge-false gauge-pair gauge-mod gauge-div; do
    prefix="t$(width "$tenant")-a$(width "${app[$name]}")-"
    store=$base/stores/$prefix
    echo "\$ fill $name.qnt $name.spec.qnt"
    "$out/fill" "$here/$name.qnt" "$base/$name.spec.qnt" "$out/read"; echo "exit $? $(cat "$out/read")"
    echo "\$ temper-admission --bundle $name.spec.qnt --store $store"
    began=$(date +%s%N)
    PATH=$tools "$built/temper-admission" --bundle "$base/$name.spec.qnt" --store "$store" >"$out/admission.$name" 2>&1
    code=$?
    cat "$out/admission.$name"
    echo "exit $code in $(( ($(date +%s%N) - began) / 1000000 )) ms"
    hash[$name]=$(sed -n 's/^admission: \(admitted\|refused\) \([0-9a-f]*\):.*/\2/p' "$out/admission.$name")
    for verdict in $(find "$store" -name '*.verdict' 2>/dev/null); do
        echo "---- ${verdict#"$base"/}, $(wc -c <"$verdict") bytes"
        cat "$verdict"
        echo
    done
done

# ---- admission again on the admitted app, into a store of its own: the same verdict? ----
again=$base/again
PATH=$tools "$built/temper-admission" --bundle "$base/gauge.spec.qnt" --store "$again" >"$out/admission.again" 2>&1
echo "admission again on gauge.spec.qnt: exit $? $(cut -c1-90 "$out/admission.again")"
first=$(find "$base/stores" -path "*${hash[gauge]}*" -name '*.verdict' | head -n 1)
second=$(find "$again" -name '*.verdict' | head -n 1)
cmp "$first" "$second" && echo "the two verdicts are the same bytes, $(sha256sum <"$first" | cut -c1-16)"

# ---- the owner deploys each, on the node that has run all along ----
for name in gauge gauge-false gauge-pair gauge-mod gauge-div; do
    call ann POST "/apps/${app[$name]}/bundles" "$base/$name.spec.qnt"
done
sleep 2

# ---- the admitted app's rules at run time: tick a gauge to 499, then the 500th ----
g="/apps/${app[gauge]}/tdata/Gauge('one')"
call ann POST "$g/App.start" "$(body '{}')"
call ann POST "$g/App.tick" "$(body '{}')"
call ann GET "$g"
quiet=1 ok=0 other=
for i in $(seq 2 499); do
    call ann POST "$g/App.tick" "$(body '{}')"
    if [ "$code" = 200 ]; then ok=$((ok + 1)); else other="$other $i:$code:$(cat "$out/said")"; fi
done
quiet=
echo "ticks 2 to 499: $ok answered 200; others:${other:- none}"
call ann GET "$g"
call ann POST "$g/App.tick" "$(body '{}')"
call ann POST "$g/App.tick" "$(body '{}')"
call ann GET "$g"
call ann POST "$g/App.stop" "$(body '{}')"
call ann GET "$g"
h="/apps/${app[gauge]}/tdata/Gauge('two')"
call ann POST "$h/App.start" "$(body '{}')"
call ann POST "$h/App.tick" "$(body '{}')"
call ann GET "$h"

# ---- the gauge that counts down: past the 100th tick, what a move computes of % and / ----
m="/apps/${app[gauge-div]}/tdata/Gauge('down')"
call ann POST "$m/App.start" "$(body '{}')"
quiet=1 ok=0 other=
for i in $(seq 1 99); do
    call ann POST "$m/App.tick" "$(body '{}')"
    if [ "$code" = 200 ]; then ok=$((ok + 1)); else other="$other $i:$code:$(cat "$out/said")"; fi
done
quiet=
echo "ticks 1 to 99: $ok answered 200; others:${other:- none}"
for i in 100 101 102 103 104; do call ann POST "$m/App.tick" "$(body '{}')"; done
call ann GET "$m"

# ---- what the pinned Quint says of the same two numbers ----
quint=$(PATH=$tools command -v quint)
echo "\$ quint, $quint, $(PATH=$tools quint --version 2>&1 | tail -n 1)"
printf -- '-101 / 2\n-101 %% 2\n(-101 / 2) * 2 + (-101 %% 2)\n' | PATH=$tools timeout 120 quint 2>&1 | tail -n 8

# ---- the apps admission refused: what a caller meets ----
for name in gauge-false gauge-pair gauge-mod; do
    call ann POST "/apps/${app[$name]}/tdata/Gauge('one')/App.start" "$(body '{}')"
done

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null; pid=
rm -f "$keys/curl.conf"
echo "---- node log, but each request's line"
grep -v '^serve: \(POST\|GET\) \|said Applied' "$out/node.log" | sort | uniq -c | sort -rn | head -n 40
echo "---- moves applied: $(grep -c 'said Applied' "$out/node.log")"
