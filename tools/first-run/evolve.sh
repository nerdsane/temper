#!/bin/bash
# A new version of a deployed app, on a real node, as checks/44-serve-evolves reads it: tools/first-run/evolve.sh <run
# directory> <bucket endpoint> <bucket name> <file of the bucket's keys>. From a checkout with temper-serve,
# temper-admission, temper-seeds and temper-check built. Bucket, admission and node are separate processes. Every key is
# made here, for this run, and nothing prints one.
#
# The owner deploys docs/first-run/spec.qnt and stores a note under it. Then each later version goes as an author sends
# one: its marked part written by the real generator, admission told the version it replaces (`--parent`), and the
# proposal over HTTP. notes-signed.qnt adds a move and is admitted and deployed, and the stored note takes that move.
# notes-tagged.qnt gives each note a field the stored one lacks, and is refused. The same additive version admitted as
# though it were a first version, with no parent named, is refused at its route. A status read after each says what the
# app serves.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4
built=${CARGO_TARGET_DIR:-$root/target}/debug
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
first=$root/docs/first-run/spec.qnt
port=${FIRST_RUN_PORT:-18080}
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
"$root/tools/first-run/node-keys.sh" "$keys"
umask 022

# ---- the author's tool: each later version's marked part, by the real generator ----
rustc --edition 2024 -o "$base/fill" -L "dependency=$built/deps" --extern "temper_check=$built/libtemper_check.rlib" \
    --extern "temper_ir=$built/libtemper_ir.rlib" "$root/checks/authoring-pilot/fill.rs" || exit 1
for later in notes-signed notes-tagged; do
    "$base/fill" "$root/docs/first-run/$later.qnt" "$base/out/$later.qnt" "$base/out/$later.read" || exit 1
    echo "\$ fill docs/first-run/$later.qnt  # the loader read: $(cat "$base/out/$later.read")"
done
# The additive version again, one comment apart, so it is a bundle of its own that admission is told nothing of.
{ echo "// the same version, admitted as though nothing were deployed"; cat "$base/out/notes-signed.qnt"; } \
    >"$base/out/notes-signed-unparented.qnt"

"$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
    --bucket-keys "$bucket_keys" --node 1 --data "$base/data" --root-key "$keys/root" \
    --platform-issuer "$keys/operator-issuer" --messaging ":$((port + 1))" --node-authority "$keys/node-authority.pem" \
    --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" --stores "$base/stores" \
    --kernel-commit "$(git -C "$root" rev-parse HEAD)" >>"$base/out/node.log" 2>&1 &
pid=$!
echo "\$ temper-serve --listen :$port --bucket-endpoint $endpoint --bucket $bucket --data $base/data --stores $base/stores  # pid $pid"
for _ in $(seq 1 900); do
    grep -q 'listening on' "$base/out/node.log" && break
    kill -0 "$pid" 2>/dev/null || { echo "the node exited"; tail -n 20 "$base/out/node.log"; exit 1; }
    sleep 0.2
done

# ---- one request, printed as `$ curl ...  # as <who>` and then its status and body; a credential goes in a file curl
# reads, so no command line shows it ----
n=0
call() { # <who> <method> <path> [file holding the body]
    local who=$1 method=$2 path=$3 body=${4:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: evolve-run-$n" --data-binary "@${body:-/dev/null}")
    fi
    code=$(curl -sS --max-time 120 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
number() { sed -n "s/.*\"$1\":\\([0-9][0-9]*\\).*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }
# Follows the app's status with ?after= until every node holding its actors has adopted the deploy at this position, at
# most this many answers: a waiter's way, which asks again only when what it was told has moved.
follow() { # <path> <position>
    local path=$1 position=$2 version
    call platform GET "$path"
    for _ in $(seq 1 20); do
        [ "$code" = 200 ] || { echo "a status was answered $code"; return 1; }
        [ "$(number adopted_through)" -ge "$position" ] 2>/dev/null && { echo "adopted everywhere through $position"; return 0; }
        version=$(said version)
        [ -n "$version" ] || { echo "a status with no version"; return 1; }
        call platform GET "$path?after=$version"
    done
    echo "the deploy at $position was never adopted everywhere"
}
admit() { # <name it is shown by> <spec> [the hash of the version it replaces]
    local over=()
    [ -n "${3:-}" ] && over=(--parent "$3")
    echo "\$ temper-admission --bundle $1 --store stores/$prefix ${over[*]}"
    PATH=$tools "$built/temper-admission" --bundle "$2" --store "$base/stores/$prefix" "${over[@]}" |
        sed "s#$base/##g" | tee "$base/out/admission"
    echo "exit ${PIPESTATUS[0]}"
}
width() { printf '%32s' "$1" | tr ' ' 0; }

# ---- a tenant, its issuer and one app ----
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill -9 "$pid"; exit 1; }
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
call ann POST /apps "$(body '{"readable_name":"notes"}')"
app=$(said app)
[ -n "$app" ] || { echo "no app"; kill -9 "$pid"; exit 1; }
prefix="t$(width "$tenant")-a$(width "$app")-"
record="/apps/$app/tdata/Note('kept')"

# ---- the first version, deployed, and a note stored under it ----
admit spec.qnt "$first"
call ann POST "/apps/$app/bundles" "$first"
first_hash=$(said bundle) first_at=$(number position)
follow "/status/$app" "${first_at:-0}"
call ann POST "$record/App.write" "$(body '{"says":"stored under the first version"}')"
call ann POST "$record/App.sign" "$(body '{"says":"no first version signs"}')"

# ---- an additive version over it: admitted against the version it replaces, deployed, and taken up ----
admit notes-signed.qnt "$base/out/notes-signed.qnt" "$first_hash"
call ann POST "/apps/$app/bundles" "$base/out/notes-signed.qnt"
second_hash=$(said bundle) second_at=$(number position)
echo "second version: ${second_hash:-none} at ${second_at:-none}"
follow "/status/$app" "${second_at:-0}"
call ann POST "$record/App.sign" "$(body '{"says":"signed under the second version"}')"
call ann GET "$record"

# ---- a version whose stored note would strand: refused, and the second version stays served ----
admit notes-tagged.qnt "$base/out/notes-tagged.qnt" "${second_hash:-$first_hash}"
call ann POST "/apps/$app/bundles" "$base/out/notes-tagged.qnt"
call platform GET "/status/$app"
echo "\$ the status after the stranding version names $(said bundle)"

# ---- the additive version, admitted as a first version, compared with nothing: refused at its route ----
admit notes-signed-unparented.qnt "$base/out/notes-signed-unparented.qnt"
call ann POST "/apps/$app/bundles" "$base/out/notes-signed-unparented.qnt"
call platform GET "/status/$app"
echo "\$ the status after the version compared with nothing names $(said bundle)"

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf"
echo "first ${first_hash:-none} second ${second_hash:-none}"
