#!/bin/bash
# A user's run of the authoring pilot's path: an app of one's own, written from a plain description against the library and
# small app the pilot's sessions get, tried through `checks/authoring-pilot/admit` (the production generator, then the
# production admission), then served by a running `temper-serve` over HTTP from another process, with one of the pilot's own
# bundles, `pages`, beside it.
# From a checkout's root, with temper-serve and temper-admission built, docker and the bucket's image.
# usage: use.sh <the authored app> [the same with a rule] [seconds to wait for a page's escalation, 330 by default]
set -u
root=$(pwd)
authored=$1 with_rule=${2:-} escalation_wait=${3:-330}
built=$root/target/debug
base=$HOME/user-authoring-pilot/run-$(date -u +%H%M%S)
mkdir -p "$base"/{keys,secrets,s3data,out,stores,data,apps}
: >"$base/pids"
image=docker.io/chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0
name=user-authoring-pilot-$$
trap 'for p in $(cat "$base/pids"); do kill -9 $p 2>/dev/null; done; docker rm -f "$name" >/dev/null 2>&1' EXIT
echo "commit $(git log --oneline -1 | cut -c1-80)"
echo "host $(hostname), load $(cut -d' ' -f1-3 /proc/loadavg), $(nproc) threads"
echo "run directory $base"

# ---- each app as an author's try: the pilot's one try, then the same generator's whole form, which is what gets proposed ----
fill=${CARGO_TARGET_DIR:-$root/target}/checks/83-authoring-pilot/authoring-pilot/fill
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
try() { # <name> <authored file>
    echo "\$ checks/authoring-pilot/admit < $2"
    checks/authoring-pilot/admit <"$2" | sed 's/[0-9a-f]\{64\}/<hash>/g; s#/tmp/[^ ]*#<scratch>#g'
    echo "exit ${PIPESTATUS[0]}"
    "$fill" "$2" "$base/apps/$1.qnt" "$base/apps/$1.read" || { echo "the generator refused $2"; exit 1; }
}
try shelf "$authored"
# A rule gets verdicts from admission itself, and admission stops a bundle with one at the step that has not landed, so it is
# tried and not served.
[ -n "$with_rule" ] && try shelf-rules "$with_rule"
try pages checks/authoring-pilot/apps/pages/spec.qnt
try pages-readable docs/used-as-a-user/authoring-pilot/pages-readable.qnt

# ---- the bucket, as checks/44-serve-runs and docs/FIRST-RUN.md make one ----
(umask 077
    { openssl rand -hex 12; openssl rand -hex 24; } >"$base/secrets/keys"
    { read -r access; read -r secret; } <"$base/secrets/keys"
    printf '{"identities":[{"name":"run","credentials":[{"accessKey":"%s","secretKey":"%s"}],"actions":["Admin","Read","Write","List"]}]}' \
        "$access" "$secret" >"$base/secrets/s3.json"
    printf 'user = "%s:%s"\naws-sigv4 = "aws:amz:us-east-1:s3"\n' "$access" "$secret" >"$base/secrets/curl.conf")
s3port=$((20000 + RANDOM % 20000))
docker run -d --name "$name" --user "$(id -u):$(id -g)" -p "127.0.0.1:$s3port:8333" -v "$base/s3data:/data" \
    -v "$base/secrets/s3.json:/s3.json:ro" "$image" server -dir=/data -s3 -s3.config=/s3.json -s3.port=8333 \
    -volume.max=20 -master.volumeSizeLimitMB=128 >/dev/null || { echo "the bucket did not start"; exit 2; }
endpoint=http://127.0.0.1:$s3port
bucket=shelf
s3() { curl -s --config "$base/secrets/curl.conf" -o /dev/null -w '%{http_code}' "$@"; }
echo ready >"$base/ready"
for _ in $(seq 1 60); do
    s3 -X PUT "$endpoint/$bucket" >/dev/null
    [ "$(s3 -T "$base/ready" "$endpoint/$bucket/ready")" = 200 ] && break
    sleep 1
done
[ "$(s3 -X DELETE "$endpoint/$bucket/ready")" = 204 ] || { echo "the bucket did not come up"; exit 2; }
quick=0
for i in $(seq 1 120); do
    t=$(curl -s --config "$base/secrets/curl.conf" -o /dev/null -w '%{time_total}' -T "$base/ready" "$endpoint/$bucket/settle-$i")
    case "$t" in 0.*) quick=$((quick + 1)) ;; *) quick=0 ;; esac
    [ "$quick" -ge 3 ] && break
    sleep 1
done
echo "bucket $bucket at $endpoint, SeaweedFS by digest, writes settled after $i tries"

# ---- keys made for this run, as tools/first-run/run.sh makes them; no key or credential is printed ----
token="python3 -I $root/tools/first-run/token.py"
keys=$base/keys
chmod 700 "$keys"
ulimit -n "$(ulimit -Hn)"
umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
operator=https://operator.user-pilot.invalid/ site=https://site.user-pilot.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" records subject-una >"$keys/una.token"
$token sign "$keys/site.pem" k1 "$site" records subject-una shelf-agent >"$keys/agent.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ben >"$keys/ben.token"
for who in platform una agent ben; do printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$keys/$who.conf"; done
: >"$keys/none.conf"
umask 022

# ---- the node, one life, with no app at its start: it learns each app from what admission writes under --stores ----
port=$((40000 + RANDOM % 10000))
start_node() {
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$base/secrets/keys" --node 1 --data "$base/data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --stores "$base/stores" >>"$base/out/node.log" 2>&1 &
    pid=$!
    echo "$pid" >>"$base/pids"
    echo "\$ temper-serve --listen :$port --node 1 --data <run>/data --stores <run>/stores   # pid $pid"
    for _ in $(seq 1 900); do
        grep -q 'listening on' "$base/out/node.log" && return 0
        if ! kill -0 "$pid" 2>/dev/null; then
            echo "the node exited: $(tail -n 1 "$base/out/node.log")"
            tries=$((${tries:-0} + 1))
            if grep -q 'probe failed' "$base/out/node.log" && [ "$tries" -lt 6 ]; then
                mv "$base/out/node.log" "$base/out/node-try$tries.log"
                sleep 5; start_node; return $?
            fi
            return 1
        fi
        sleep 0.2
    done
    echo "the node did not come up"; return 1
}
start_node || exit 1

n=0
call() { # <who> <method> <path> [body] [idempotency key]
    local who=$1 method=$2 path=$3 body=${4-} key=${5:-} args=()
    n=$((n + 1))
    if [ "$method" = POST ]; then
        printf '%s' "$body" >"$base/out/req-$n"
        args=(-X POST -H "Idempotency-Key: ${key:-use-$n}" --data-binary "@$base/out/req-$n")
    fi
    code=$(curl -sS --max-time 120 --config "$keys/$who.conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "http://127.0.0.1:$port$path")
    echo "\$ curl -X $method $path${body:+ '$body'}  # as $who${key:+, key $key}"
    echo "$code $(cut -c1-700 "$base/out/said")"
}
post_file() { # <who> <path> <file>
    n=$((n + 1))
    code=$(curl -sS --max-time 120 --config "$keys/$1.conf" -o "$base/out/said" -w '%{http_code}' -X POST \
        -H "Idempotency-Key: use-$n" --data-binary "@$3" "http://127.0.0.1:$port$2")
    echo "\$ curl -X POST $2 --data-binary @<$(basename "$3")>  # as $1"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
width() { printf '%32s' "$1" | tr ' ' 0; }

call platform POST /tenants '{}'
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant"; exit 1; }
call platform POST "/tenants/$tenant/issuers" "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}"

deploy() { # <readable name> <filled spec> -> $app
    call una POST /apps "{\"readable_name\":\"$1\"}"
    app=$(said app)
    [ -n "$app" ] || { echo "no app"; exit 1; }
    local store=$base/stores/t$(width "$tenant")-a$(width "$app")-
    echo "\$ temper-admission --bundle <$(basename "$2")> --store <the app's store>"
    PATH=$tools "$built/temper-admission" --bundle "$2" --store "$store" | sed 's#/[^ ]*/stores/#<stores>/#'
    post_file una "/apps/$app/bundles" "$2"
}

echo "==== my app, shelf ===="
deploy shelf "$base/apps/shelf.qnt"
shelf=$app
book() { echo "/apps/$shelf/tdata/Book('$1')"; }
call una GET "/apps/$shelf/\$metadata"
call una POST "$(book dune)/App.add" '{"title":"Dune"}'
call una POST "$(book blank)/App.add" '{"title":""}'
call agent POST "$(book other)/App.add" '{"title":"An agent adds"}'
call agent POST "$(book dune)/App.borrow" '{}' borrow-1
call una GET "$(book dune)"
call agent GET "$(book dune)"
call agent POST "$(book dune)/App.borrow" '{}' borrow-1
call agent POST "$(book dune)/App.give_back" '{}'
call ben POST "$(book dune)/App.give_back" '{}'
call una POST "$(book dune)/App.retire" '{}'
call una POST "$(book dune)/App.give_back" '{}'
call una GET "$(book dune)"
call ben POST "$(book dune)/App.borrow" '{}'
call ben GET "$(book dune)"
call ben POST "$(book dune)/App.give_back" '{}'
call una POST "$(book dune)/App.retire" '{}'
call ben POST "$(book dune)/App.borrow" '{}'
call una GET "$(book dune)"
call una POST "$(book nowhere)/App.borrow" '{}'
call none GET "$(book dune)"
call none POST "$(book dune)/App.borrow" '{}'

echo "==== the pilot's bundle, pages, and the same with a read statement added, as a second app ===="
deploy pages "$base/apps/pages.qnt"
pages=$app
deploy pages-readable "$base/apps/pages-readable.qnt"
readable=$app
page() { echo "/apps/$pages/tdata/Page('$1')"; }
rpage() { echo "/apps/$readable/tdata/Page('$1')"; }
call una POST "$(page db)/App.raise" '{"service":"db","summary":"the database is down"}'
call una POST "$(rpage db)/App.raise" '{"service":"db","summary":"the database is down"}'
raised=$(date -u +%s)
call una GET "$(page db)"
call una GET "$(rpage db)"
call agent POST "$(page web)/App.raise" '{"service":"web","summary":"the site is slow"}'
call agent POST "$(page web)/App.acknowledge" '{}'
call agent POST "$(page web)/App.resolve" '{"note":"an agent may not"}'
call ben POST "$(page web)/App.resolve" '{"note":"not the handler"}'
call una POST "$(page web)/App.resolve" '{"note":"restarted the web tier"}'
call una POST "$(page web)/App.acknowledge" '{}'
call none POST "$(page db)/App.acknowledge" '{}'
call una POST "$(rpage db)/App.escalate" '{}'
call platform POST "$(rpage db)/App.escalate" '{}'
for at in $escalation_wait $((escalation_wait + 300)); do
    left=$((raised + at - $(date -u +%s)))
    echo "\$ sleep $left   # both pages db were raised $at s before the reads below; each escalates after 300 s with nobody acknowledging"
    [ "$left" -gt 0 ] && sleep "$left"
    call una GET "$(page db)"
    call una GET "$(rpage db)"
done
call una POST "$(page db)/App.acknowledge" '{}'
call una POST "$(rpage db)/App.acknowledge" '{}'
call una GET "$(rpage db)"

echo "---- the node's log, serve: lines, ids shortened"
sed 's/t[0-9a-f]\{32\}-a[0-9a-f]\{32\}-/t…-a…-/g; s/[0-9a-f]\{64\}/<hash>/g' "$base/out/node.log" | grep -E '^(serve|node):'
echo "---- what the gate prints of the pilot's numbers"
python3 -I checks/authoring-pilot/sessions.py report
echo "run directory kept: $base"
