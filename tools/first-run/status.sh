#!/bin/bash
# A running node's status (S-CLUSTER-07), as checks/44-serve-status reads it: tools/first-run/status.sh <run directory> <bucket
# endpoint> <bucket name> <file of the bucket's keys> [tenant]. From a checkout with temper-serve, temper-admission and temper-seeds
# built. Bucket, admission and node are separate processes. Every key is made here, for this run, and nothing prints one.
#
# The platform reads the cluster's status and one app's, and waits on that app's with ?after= while the app's owner deploys
# it: the deploy answers at once (decision 191 (o)), and the wait is answered once the node serves the deploy, which says
# the latest deploy every node holding the app's actors has adopted. With `tenant`, the owner of an app whose policy lets
# owners read its status then reads it and waits on it, and a person of the tenant whom it doesn't is refused, as is the
# owner of an app whose policy says nothing of it.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4 tenant_reads=${5:-}
built=${CARGO_TARGET_DIR:-$root/target}/debug
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
plain=$root/docs/first-run/spec.qnt
reads_status=$root/docs/first-run/status.qnt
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
$token sign "$keys/site.pem" k1 "$site" records subject-cara >"$keys/cara.token"
"$root/tools/first-run/node-keys.sh" "$keys"
umask 022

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
conf_for() { # <who> <file>
    { [ "$1" = none ] || printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$1.token")"; } >"$2"
}
call() { # <who> <method> <path> [file holding the body]
    local who=$1 method=$2 path=$3 body=${4:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    conf_for "$who" "$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: status-run-$n" --data-binary "@${body:-/dev/null}")
    fi
    code=$(curl -sS --max-time 120 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
number() { sed -n "s/.*\"$1\":\\([0-9][0-9]*\\).*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }
# A wait, in the background, whose answer goes to its own file: `$ wait <path>  # as <who>` and then what it was answered.
waits() { # <who> <path> <file>
    local conf="$keys/wait-$1.conf"
    conf_for "$1" "$conf"
    (code=$(curl -sS --max-time 120 --config "$conf" -o "$3.body" -w '%{http_code}' "$url$2")
        echo "$code $(cat "$3.body")" >"$3") &
    echo "\$ wait $url$2  # as $1"
}
# Follows one status with ?after= until what it says has this deploy everywhere, at most this many answers: a waiter's way,
# which asks again only when what it was told has moved.
follow() { # <who> <path> <position>
    local who=$1 path=$2 position=$3 version
    call "$who" GET "$path"
    for _ in $(seq 1 20); do
        [ "$code" = 200 ] || { echo "a status was answered $code"; return 1; }
        [ "$(number adopted_through)" -ge "$position" ] 2>/dev/null && { echo "adopted everywhere through $position"; return 0; }
        version=$(said version)
        [ -n "$version" ] || { echo "a status with no version"; return 1; }
        call "$who" GET "$path?after=$version"
    done
    echo "the deploy at $position was never adopted everywhere"
}
admit() { # <app's key prefix> <spec>
    local store=$base/stores/$1
    echo "\$ temper-admission --bundle $2 --store $store"
    PATH=$tools "$built/temper-admission" --bundle "$2" --store "$store" | tee "$base/out/admission"
    echo "exit ${PIPESTATUS[0]}"
}
width() { printf '%32s' "$1" | tr ' ' 0; }

# ---- a tenant, its issuer, and two apps of one person ----
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill -9 "$pid"; exit 1; }
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
call ann POST /apps "$(body '{"readable_name":"notes"}')"
app=$(said app)
call ann POST /apps "$(body '{"readable_name":"notes whose owners read their status"}')"
watched=$(said app)
[ -n "$app" ] && [ -n "$watched" ] || { echo "no app"; kill -9 "$pid"; exit 1; }

# ---- the platform's status, and a wait on one app's while its owner deploys it ----
call platform GET /status
call platform GET "/status/$app"
version=$(said version)
waits platform "/status/$app?after=$version" "$base/out/waited"
admit "t$(width "$tenant")-a$(width "$app")-" "$plain"
call ann POST "/apps/$app/bundles" "$plain"
deployed=$(number position)
hash=$(said bundle)
for _ in $(seq 1 600); do
    [ -s "$base/out/waited" ] && break
    sleep 0.2
done
echo "\$ the wait on /status/$app was answered"
cat "$base/out/waited" 2>/dev/null || echo "nothing"
follow platform "/status/$app" "${deployed:-0}"

if [ "$tenant_reads" = tenant ]; then
    # An app whose policy says nothing of its status: its owner is not let in.
    call ann GET "/apps/$app/status"
    # An app whose policy lets its owners read its status: its owner deploys it and waits for it; another person of the
    # tenant may not read it.
    admit "t$(width "$tenant")-a$(width "$watched")-" "$reads_status"
    call ann POST "/apps/$watched/bundles" "$reads_status"
    watched_at=$(number position)
    # The platform gives the app's maker its `owner` role, as UniKon's control plane gives each installer, through the
    # platform's grant route, which the library's built-in statements permit (S-POLICY-09, decision 192 (d)).
    call platform POST "/tenants/$tenant/apps/$watched/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
    follow ann "/apps/$watched/status" "${watched_at:-0}"
    call cara GET "/apps/$watched/status"
fi

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf" "$keys"/wait-*.conf
echo "deployed $hash at ${deployed:-none}"
