#!/bin/bash
# Two running nodes on one bucket: tools/first-run/two-nodes.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys>
# From a checkout with temper-serve, temper-admission and temper-seeds built, as tools/first-run/run.sh runs one. Each node
# has its own disk, listener and Messaging port, and both read one --stores and start with no --app, so each finds the app
# in its store as it runs: the path an app installed through the front takes. Through node 1: a tenant, an issuer, an app,
# admission, its deploy and a role given. Through node 2: a dozen notes, each its own actor, which node 2 takes as it is
# first asked; node 1 reads each, handing the read on to node 2. Then both nodes die by kill -9 and come back, with no
# --app, and node 1 is asked to read every note again, so its first asks are handed on to a node that has heard nothing of
# the app this life (DST finding 189's other-node case). Every key is made here, for this run, and nothing prints one; both
# lives end by kill -9.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4
built=${CARGO_TARGET_DIR:-$root/target}/debug
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
spec=$root/docs/first-run/spec.qnt
port=${FIRST_RUN_PORT:-18080}
notes=${FIRST_RUN_NOTES:-12}
mkdir -p "$base/keys" "$base/data-1" "$base/data-2" "$base/out" "$base/stores"
ulimit -n "$(ulimit -Hn)"
keys=$base/keys
chmod 700 "$keys"
pids=(0 0 0)

# ---- what is made for this run; both nodes hold one certificate, since nodes check the name temperd ----
umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
operator=https://operator.first-run.invalid/ site=https://site.first-run.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ann >"$keys/ann.token"
$token sign "$keys/site.pem" k1 "$site" records subject-cara >"$keys/cara.token"
"$root/tools/first-run/node-keys.sh" "$keys"
umask 022

# ---- a node, as its own process: node <n>, listening on port + 10(n - 1), its Messaging the port after ----
listen_of() { echo $((port + 10 * ($1 - 1))); }
start_node() {
    local n=$1 at
    at=$(listen_of "$n")
    "$built/temper-serve" --listen ":$at" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$bucket_keys" --node "$n" --data "$base/data-$n" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --messaging ":$((at + 1))" --node-authority "$keys/node-authority.pem" \
        --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" --stores "$base/stores" \
        >>"$base/out/node-$n.log" 2>&1 &
    pids[n]=$!
    echo "\$ temper-serve --node $n --listen :$at --messaging :$((at + 1)) --data $base/data-$n --stores $base/stores  # pid ${pids[n]}"
}
wait_for_life() { # <node> <lives>
    for _ in $(seq 1 900); do
        [ "$(grep -c 'listening on' "$base/out/node-$1.log")" -ge "$2" ] && return 0
        kill -0 "${pids[$1]}" 2>/dev/null || { echo "node $1 exited"; tail -n 20 "$base/out/node-$1.log"; exit 1; }
        sleep 0.2
    done
    echo "node $1 did not come up"; kill -9 "${pids[1]}" "${pids[2]}" 2>/dev/null; exit 1
}
kill_both() {
    echo "\$ kill -9 ${pids[1]} ${pids[2]}"; kill -9 "${pids[1]}" "${pids[2]}" 2>/dev/null
    wait "${pids[1]}" "${pids[2]}" 2>/dev/null
}

# ---- one request to one node; a credential goes in a file curl reads, so no command line shows it ----
n=0
call() { # <node> <who> <method> <path> [file holding the body]
    local at who=$2 method=$3 path=$4 body=${5:-} conf="$keys/curl.conf" args=()
    at=$(listen_of "$1")
    n=$((n + 1))
    { [ "$who" = none ] || printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")"; } >"$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: two-nodes-$n" --data-binary "@${body:-/dev/null}")
    fi
    code=$(curl -sS --max-time 120 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "http://127.0.0.1:$at$path")
    echo "\$ curl -X $method :$at$path  # as $who, to node $1"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }

# ---- the first lives: both nodes, in a bucket no earlier run used ----
start_node 1
wait_for_life 1 1
start_node 2
wait_for_life 2 1
call 1 platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill_both; exit 1; }
call 1 platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
call 1 ann POST /apps "$(body '{"readable_name":"notes"}')"
app=$(said app)
[ -n "$app" ] || { echo "no app"; kill_both; exit 1; }
width() { printf '%32s' "$1" | tr ' ' 0; }
prefix="t$(width "$tenant")-a$(width "$app")-"
store=$base/stores/$prefix
echo "\$ temper-admission --bundle docs/first-run/spec.qnt --store $store"
PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$store" >"$base/out/admission" 2>&1
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
echo "admission: ${hash:+admitted $hash}${hash:-refused}"
[ -n "$hash" ] || { kill_both; exit 1; }
call 1 ann POST "/apps/$app/bundles" "$spec"
# The platform gives the app's maker its `owner` role, as UniKon's control plane gives each installer, through the
# platform's grant route, which the library's built-in statements permit (S-POLICY-09, decision 192 (d)).
call 1 platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
call 1 ann POST "/apps/$app/grants" "$(body '{"subject":"subject-cara","role":"closer"}')"
sleep 1
# Each note is written through node 2, which takes its actor as it is first asked, so node 2 holds them all; node 1 then
# reads each, handing the read on to node 2.
for i in $(seq 1 "$notes"); do
    call 2 ann POST "/apps/$app/tdata/Note('n$i')/App.write" "$(body "{\"says\":\"note $i\"}")"
done
echo "---- node 1 reads every note, which node 2 holds"
for i in $(seq 1 "$notes"); do
    call 1 ann GET "/apps/$app/tdata/Note('n$i')"
done

# ---- both nodes die, and come back on their own disks and the bucket, with no --app ----
kill_both
start_node 1
start_node 2
wait_for_life 1 2
wait_for_life 2 2
sleep 1
echo "---- after the restart: node 1 reads every note"
for i in $(seq 1 "$notes"); do
    call 1 ann GET "/apps/$app/tdata/Note('n$i')"
done
kill_both
rm -f "$keys/curl.conf"
