#!/bin/bash
# A user's run of what S-COMMIT-03 promises, from outside: a jar app, HTTP from another process, a bucket server, files
# on disk, a kill -9.
# Run from the root of a checkout, with docker and the bucket's image: bash docs/used-as-a-user/idempotent-retries/use.sh
# It builds temper-serve and temper-admission, fills the app's marked part with the generator that docs/ names
# (checks/authoring-pilot/fill.rs, as checks/authoring-pilot/admit compiles it), and keeps its run under ~/user-ir/.
set -u
root=$(pwd)
here=$root/docs/used-as-a-user/idempotent-retries
built=$root/target/debug
base=$HOME/user-ir/run-$(date -u +%H%M%S)
mkdir -p "$base"/{keys,secrets,s3data,out,stores,data1}
: >"$base/pids"
image=docker.io/chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0
name=user-ir-$$
trap 'for p in $(cat "$base/pids"); do kill -9 $p 2>/dev/null; done; docker rm -f "$name" >/dev/null 2>&1' EXIT
echo "commit $(git log --oneline -1 | cut -c1-80)"
echo "host $(hostname), load $(cut -d' ' -f1-3 /proc/loadavg), $(nproc) threads"
echo "run directory $base"

# ---- the programs, and the app's marked part by the generator ----
start=$(date +%s)
cargo build -q -p temper-serve -p temper-admission -p temper-check -p temper-ir -p temper-sim || { echo "build failed"; exit 2; }
rustc --edition 2024 -o "$base/fill" -L "dependency=$built/deps" --extern "temper_check=$built/libtemper_check.rlib" \
    --extern "temper_ir=$built/libtemper_ir.rlib" checks/authoring-pilot/fill.rs || { echo "fill did not build"; exit 2; }
echo "built in $(( $(date +%s) - start )) s"
"$base/fill" "$here/jars.qnt" "$base/jars.qnt" "$base/out/read"; echo "fill exit $?: $(cat "$base/out/read" 2>/dev/null)"
spec=$base/jars.qnt
[ -s "$spec" ] || exit 1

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
bucket=jars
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

# ---- keys made for this run, as tools/first-run/run.sh makes them, never printed ----
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
keys=$base/keys
chmod 700 "$keys"
ulimit -n "$(ulimit -Hn)"
umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
operator=https://operator.user-ir.invalid/ site=https://site.user-ir.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" records subject-ann >"$keys/ann.token"
$token sign "$keys/site.pem" k1 "$site" records subject-cara >"$keys/cara.token"
for who in platform ann cara; do printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$keys/$who.conf"; done
umask 022

# ---- a node is a process; a life is one start of it ----
start_node() { # <tag> <port> <data> [more args]
    local tag=$1 port=$2 data=$3; shift 3
    [ -s "$keys/node.pem" ] || "$root/tools/first-run/node-keys.sh" "$keys"
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$base/secrets/keys" --node 1 --data "$data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --messaging :0 --node-authority "$keys/node-authority.pem" --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" \
        --stores "$base/stores" "$@" >>"$base/out/node-$tag.log" 2>&1 &
    last_pid=$!
    echo "$last_pid" >>"$base/pids"
    echo "\$ temper-serve --listen :$port --node 1 --data ${data#$base/} --stores stores ${*:+--app <the jars app>}   # life $tag, pid $last_pid"
    for _ in $(seq 1 900); do
        grep -q 'listening on' "$base/out/node-$tag.log" && return 0
        if ! kill -0 "$last_pid" 2>/dev/null; then
            echo "life $tag exited: $(tail -n 1 "$base/out/node-$tag.log")"
            tries=$((${tries:-0} + 1))
            if grep -q 'probe failed' "$base/out/node-$tag.log" && [ "$tries" -lt 6 ]; then
                mv "$base/out/node-$tag.log" "$base/out/node-$tag-try$tries.log"
                sleep 5; start_node "$tag" "$port" "$data" "$@"; local r=$?; tries=0; return $r
            fi
            return 1
        fi
        sleep 0.2
    done
    echo "life $tag did not come up"; return 1
}

# call <who> <method> <path> <tag> [body text] [extra curl args...]: the answer in $base/out/said-<tag>, headers in hdr-<tag>.
# The key is in $KEY (unset: no Idempotency-Key header at all).
call() {
    local who=$1 method=$2 path=$3 tag=$4 body=${5-} ; shift 5 2>/dev/null || shift $#
    local args=()
    if [ "$method" = POST ]; then
        case "$body" in @*) cp "${body#@}" "$base/out/req-$tag" ;; *) printf '%s' "$body" >"$base/out/req-$tag" ;; esac
        args=(-X POST --data-binary "@$base/out/req-$tag")
        if [ -n "${KEY+set}" ]; then
            if [ -n "$KEY" ]; then args+=(-H "Idempotency-Key: $KEY"); else args+=(-H "Idempotency-Key;"); fi
        fi
    fi
    local code
    code=$(curl -sS --max-time 60 --config "$keys/$who.conf" -D "$base/out/hdr-$tag" -o "$base/out/body-$tag" -w '%{http_code}' \
        "${args[@]}" "$@" "http://127.0.0.1:$port$path" 2>"$base/out/err-$tag")
    printf '%s %s\n' "$code" "$(cat "$base/out/body-$tag" 2>/dev/null)" >"$base/out/said-$tag"
}
show() { # <tag> <what was asked>
    echo "\$ $2"
    echo "  $(cut -c1-420 "$base/out/said-$1")"
}
ask() { # <tag> <who> <method> <path> [body] [extra curl args...] -- with KEY as set by the caller
    local tag=$1 who=$2 method=$3 path=$4 body=${5-}; shift 5 2>/dev/null || shift $#
    call "$who" "$method" "$path" "$tag" "$body" "$@"
    local k=""; [ -n "${KEY+set}" ] && k=" key=${KEY:0:40}$([ ${#KEY} -gt 40 ] && echo "...(${#KEY} bytes)")"
    local x=""; [ $# -gt 0 ] && x=" $*"
    show "$tag" "$method ${path#/apps/$app}${body:+ $body}  # as $who$k$x"
}
field() { sed -n "s/.*\"$1\":\"\\{0,1\\}\\([^\",}]*\\).*/\\1/p" "$base/out/said-$2" | head -1; }
code() { cut -d' ' -f1 "$base/out/said-$1"; }
receipt() { sed 's/,"mark":"[a-z]*"//; s/,"chain_head":"[0-9a-f]*"//' "$base/out/said-$1"; }
same_receipt() { [ "$(receipt "$1")" = "$(receipt "$2")" ]; }
said_same() { if same_receipt "$1" "$2"; then echo "  the same receipt as $1's, its mark aside: yes"; else echo "  the same receipt as $1's, its mark aside: NO"; fi; }
coins() { call ann GET "/apps/$app/tdata/Jar('$1')" "read-$1-$2" ""; echo "  Jar('$1'): $(field coins "read-$1-$2") coins at position $(field position "read-$1-$2") ($(code "read-$1-$2"))"; }
jar() { echo "/apps/$app/tdata/Jar('$1')"; }

port=$((40000 + RANDOM % 10000))

# ---- a first life: a tenant, its issuer, an app, then admission ----
start_node A1 "$port" "$base/data1" || exit 1
app=
KEY=setup-1 ask t1 platform POST /tenants '{}'
tenant=$(field tenant t1)
KEY=setup-2 call platform POST "/tenants/$tenant/issuers" t2 "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}"
show t2 "POST /tenants/<t>/issuers  # as platform, the site's issuer"
KEY=setup-3 ask t3 ann POST /apps '{"readable_name":"jars"}'
app=$(field app t3)
[ -n "$app" ] || { echo "no app"; exit 1; }
width() { printf '%32s' "$1" | tr ' ' 0; }
prefix="t$(width "$tenant")-a$(width "$app")-"
store=$base/stores/$prefix
echo "\$ temper-admission --bundle jars.qnt --store <the app's store>"
PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$store" | tee "$base/out/admission"
echo "exit ${PIPESTATUS[0]}"
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || exit 1
KEY=setup-4 ask deploy ann POST "/apps/$app/bundles" "@$spec"
KEY=setup-5 call ann POST "/apps/$app/grants" own '{"subject":"subject-who-never-signed-in","ownership":true}'
show own "POST /grants {\"subject\":\"subject-who-never-signed-in\",\"ownership\":true}  # as ann, as run.sh does first"
# docs/NOT-WIRED.md: "An identity record comes with a person's first app", so Cara makes one before she is given a role.
KEY=setup-6 ask cara-first cara POST /apps '{"readable_name":"cara first"}'

echo "==== what the app's generated description says of headers ===="
unset KEY
for d in openapi.json client.py '$metadata'; do
    call ann GET "/apps/$app/$d" "desc-$d" ""
    echo "GET /apps/<app>/$d: $(code "desc-$d"), $(wc -c <"$base/out/body-desc-$d") bytes"
done
python3 -I - "$base/out/body-desc-openapi.json" <<'EOF' | tee "$base/out/headers"
import json, sys
try:
    doc = json.load(open(sys.argv[1]))
except Exception as e:
    print("openapi.json does not read as JSON:", e); sys.exit(0)
seen = {}
def walk(x):
    if isinstance(x, dict):
        if x.get("in") == "header" and "name" in x:
            seen.setdefault(x["name"], json.dumps({k: v for k, v in x.items() if k != "name"})[:300])
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(doc)
for comp in (doc.get("components") or {}).get("parameters", {}).values():
    walk(comp)
for k, v in seen.items(): print("header", k, v)
if not seen: print("no header parameter is described")
EOF
grep -o -i '[a-z_-]*\(if-match\|idempotency\|bundle\|pin\)[a-z_-]*' "$base/out/body-desc-client.py" | sort | uniq -c | head -20
pin_header=$(sed -n 's/^header \([^ ]*\) .*/\1/p' "$base/out/headers" | grep -i -m1 'bundle\|pin')
echo "the pin header, as the description names it: ${pin_header:-none named}"
key_most=$(python3 -I - "$base/out/body-desc-openapi.json" <<'EOF'
import json, sys
try: doc = json.load(open(sys.argv[1]))
except Exception: sys.exit(0)
def walk(x):
    if isinstance(x, dict):
        if x.get("in") == "header" and str(x.get("name", "")).lower() == "idempotency-key":
            m = (x.get("schema") or {}).get("maxLength")
            if m: print(m); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(doc)
EOF
)
echo "the key's bound, as the description gives it: ${key_most:-none given}"

echo "==== 1. a write with no key, an empty key, and keys of growing length ===="
KEY=k-open-a ask open-a ann POST "$(jar a)/App.open" '{"label":"a"}'
unset KEY; ask nokey ann POST "$(jar a)/App.put" '{"coins":1}'
KEY= ask emptykey ann POST "$(jar a)/App.put" '{"coins":1}'
for n in 64 128 255 256 512 1024 1025 4096 ${key_most:+$key_most $((key_most + 1))}; do
    KEY=$(printf 'k%.0s' $(seq 1 "$n")) call ann POST "$(jar a)/App.put" "len-$n" '{"coins":1}'
    echo "  a key of $n bytes: $(cut -c1-200 "$base/out/said-len-$n")"
done
KEY='run:a/b c?d=é' ask punct ann POST "$(jar a)/App.put" '{"coins":1}'
coins a 1

echo "==== 2. the same key again: same body, another body, another move, another person, another record ===="
KEY=k-put-1 ask put1 ann POST "$(jar a)/App.put" '{"coins":5}'
KEY=k-put-1 ask put1-again ann POST "$(jar a)/App.put" '{"coins":5}'
said_same put1 put1-again
KEY=k-put-1 ask put1-spaced ann POST "$(jar a)/App.put" '{ "coins" : 5 }'
KEY=k-put-1 ask put1-body ann POST "$(jar a)/App.put" '{"coins":6}'
KEY=k-put-1 ask put1-move ann POST "$(jar a)/App.take" '{"coins":5}'
KEY=k-put-1 ask put1-move-ripen ann POST "$(jar a)/App.ripen" '{}'
KEY=k-open-a ask open-a-as-put ann POST "$(jar a)/App.put" '{"coins":1}'
KEY=k-put-1 ask put1-person cara POST "$(jar a)/App.put" '{"coins":5}'
KEY=k-open-b ask open-b ann POST "$(jar b)/App.open" '{"label":"b"}'
KEY=k-put-1 ask put1-other-record ann POST "$(jar b)/App.put" '{"coins":5}'
KEY=k-put-1 ask put1-other-record-again ann POST "$(jar b)/App.put" '{"coins":5}'
coins a 2; coins b 2
unset KEY; ask read-a-full ann GET "$(jar a)"
grep -c 'k-put-1' "$base/out/body-read-a-full" | sed 's/^/  the key k-put-1 in the record'"'"'s answer, times: /'
ask hist-a ann GET "$(jar a)/\$history"
echo "  the key k-put-1 in \$history, times: $(grep -o 'k-put-1' "$base/out/body-hist-a" | wc -l)"

echo "==== 3. twenty at once under one key, then ten at once under one key with ten bodies ===="
KEY=k-open-c ask open-c ann POST "$(jar c)/App.open" '{"label":"c"}'
pids=(); for i in $(seq 1 20); do KEY=k-race call ann POST "$(jar c)/App.put" "race-$i" '{"coins":1}' & pids+=($!); done; wait "${pids[@]}"
echo "  answers: $(for i in $(seq 1 20); do printf '%s:%s@%s ' "$(code race-$i)" "$(field mark race-$i)$(field code race-$i)" "$(field position race-$i)"; done)"
pids=(); for i in $(seq 1 10); do KEY=k-race-bodies call ann POST "$(jar c)/App.put" "raceb-$i" "{\"coins\":$i}" & pids+=($!); done; wait "${pids[@]}"
echo "  answers: $(for i in $(seq 1 10); do printf 'coins=%s->%s:%s@%s ' "$i" "$(code raceb-$i)" "$(field mark raceb-$i)$(field code raceb-$i)" "$(field position raceb-$i)"; done)"
coins c 3

echo "==== 4. If-Match on a record's position, and a repeat after the record moved on by its own first attempt ===="
etag_of() { tr -d '\r' <"$base/out/hdr-$1" | sed -n 's/^[Ee][Tt][Aa][Gg]: *//p'; }
form_of() { case $1 in plain) echo "$2" ;; quoted) echo "\"$2\"" ;; weak) echo "W/\"$2\"" ;; etag) echo "$3" ;; esac; }
unset KEY; ask etag ann GET "$(jar a)"
echo "  its headers: $(tr -d '\r' <"$base/out/hdr-etag" | grep -i -v '^date\|^content-length\|^$' | tr '\n' ';')"
shape=
for s in etag plain quoted weak; do
    unset KEY; call ann GET "$(jar a)" "g-$s" ""
    pp=$(field position "g-$s"); ee=$(etag_of "g-$s")
    if [ "$s" = etag ] && [ -z "$ee" ]; then echo "  a read answers no ETag header"; continue; fi
    f=$(form_of "$s" "$pp" "$ee")
    KEY=k-if-shape-$s ask "im-$s" ann POST "$(jar a)/App.put" '{"coins":1}' -H "If-Match: $f"
    [ -z "$shape" ] && [ "$(code "im-$s")" = 200 ] && shape=$s
done
echo "  the first If-Match form taken: ${shape:-none}"
unset KEY; call ann GET "$(jar a)" etag2 ""
p2=$(field position etag2)
im=$(form_of "${shape:-plain}" "$p2" "$(etag_of etag2)")
echo "  If-Match from here on: $im (the record at position $p2)"
KEY=k-if-1 ask if1 ann POST "$(jar a)/App.put" '{"coins":2}' -H "If-Match: $im"
KEY=k-if-1 ask if1-again ann POST "$(jar a)/App.put" '{"coins":2}' -H "If-Match: $im"
said_same if1 if1-again
KEY=k-if-2 ask if2-stale ann POST "$(jar a)/App.put" '{"coins":2}' -H "If-Match: $im"
KEY=k-put-1 ask put1-stale ann POST "$(jar a)/App.put" '{"coins":5}' -H "If-Match: $im"
said_same put1 put1-stale
KEY=k-if-1 ask if1-body-stale ann POST "$(jar a)/App.put" '{"coins":3}' -H "If-Match: $im"
KEY=k-if-r ask ifr-stale ann POST "$(jar a)/App.put" '{"coins":2}' -H "If-Match: $im"
unset KEY; call ann GET "$(jar a)" etag3 ""
im3=$(form_of "${shape:-plain}" "$(field position etag3)" "$(etag_of etag3)")
KEY=k-if-r ask ifr-current ann POST "$(jar a)/App.put" '{"coins":2}' -H "If-Match: $im3"
KEY=k-if-r ask ifr-again ann POST "$(jar a)/App.put" '{"coins":2}' -H "If-Match: $im"
said_same ifr-current ifr-again
coins a 4

echo "==== 5. a pin of the bundle hash ===="
if [ -n "$pin_header" ]; then
    KEY=k-pin-served ask pin-served ann POST "$(jar a)/App.put" '{"coins":1}' -H "$pin_header: $hash"
    other=$(printf '%064d' 0)
    KEY=k-pin-other ask pin-other ann POST "$(jar a)/App.put" '{"coins":1}' -H "$pin_header: $other"
    KEY=k-put-1 ask put1-pin-other ann POST "$(jar a)/App.put" '{"coins":5}' -H "$pin_header: $other"
    said_same put1 put1-pin-other
else
    echo "  no pin header named, so none sent"
fi

echo "==== 6. a refusal keeps no key; a repeat after a role is taken ===="
KEY=k-take-1 ask take-norole cara POST "$(jar b)/App.take" '{"coins":1}'
KEY=k-grant-1 ask grant ann POST "/apps/$app/grants" '{"subject":"subject-cara","role":"taker"}'
KEY=k-grant-1 ask grant-again ann POST "/apps/$app/grants" '{"subject":"subject-cara","role":"taker"}'
sleep 1
KEY=k-take-1 ask take-role cara POST "$(jar b)/App.take" '{"coins":1}'
KEY=k-take-big ask take-big cara POST "$(jar b)/App.take" '{"coins":1000}'
KEY=k-put-big ask put-big ann POST "$(jar b)/App.put" '{"coins":1000}'
KEY=k-take-big ask take-big-again cara POST "$(jar b)/App.take" '{"coins":1000}'
KEY=k-take-big ask take-big-third cara POST "$(jar b)/App.take" '{"coins":1000}'
said_same take-big-again take-big-third
KEY=k-grant-2 ask ungrant ann POST "/apps/$app/grants/take" '{"subject":"subject-cara","role":"taker"}'
sleep 1
KEY=k-take-1 ask take-1-after cara POST "$(jar b)/App.take" '{"coins":1}'
said_same take-role take-1-after
KEY=k-take-new ask take-new-after cara POST "$(jar b)/App.take" '{"coins":1}'
KEY=k-grant-1 ask grant-other-body ann POST "/apps/$app/grants" '{"subject":"subject-cara","role":"other"}'
coins b 6

echo "==== 7. a timer's move, and a retried open that armed it ===="
KEY=k-open-d ask open-d ann POST "$(jar d)/App.open" '{"label":"d"}'
KEY=k-open-d ask open-d-again ann POST "$(jar d)/App.open" '{"label":"d"}'
said_same open-d open-d-again
KEY=k-ripen ask ripen-by-hand ann POST "$(jar d)/App.ripen" '{}'
sleep 8
KEY=k-open-d ask open-d-third ann POST "$(jar d)/App.open" '{"label":"d"}'
said_same open-d open-d-third
coins d 7
unset KEY; ask hist-d ann GET "$(jar d)/\$history"
echo "  ripen in Jar('d')'s \$history, times: $(grep -o 'ripen' "$base/out/body-hist-d" | wc -l); open, times: $(grep -o '"open"\|App.open\|:open' "$base/out/body-hist-d" | wc -l)"
coins a 7

echo "==== 8. the platform's own log: one key on POST /apps ===="
KEY=k-app-1 ask app1 ann POST /apps '{"readable_name":"second"}'
KEY=k-app-1 ask app1-again ann POST /apps '{"readable_name":"second"}'
KEY=k-app-1 ask app1-body ann POST /apps '{"readable_name":"third"}'
KEY=k-app-1 ask app1-person cara POST /apps '{"readable_name":"second"}'
KEY=k-app-1 ask app1-person-again cara POST /apps '{"readable_name":"second"}'
KEY=k-app-1 ask app1-third ann POST /apps '{"readable_name":"third"}'
KEY=k-app-1 ask app1-first ann POST /apps '{"readable_name":"second"}'
KEY=k-tenant-1 ask tenant1 platform POST /tenants '{}'
KEY=k-tenant-1 ask tenant1-again platform POST /tenants '{}'

echo "==== 9. kill -9, a new life on the same disk and bucket, and the same keys again ===="
echo "\$ kill -9 $last_pid"; kill -9 "$last_pid"; wait "$last_pid" 2>/dev/null
start_node A2 "$port" "$base/data1" --app "$prefix" "$hash" "$store/$hash" || exit 1
coins a 9
KEY=k-put-1 ask put1-life2 ann POST "$(jar a)/App.put" '{"coins":5}'
said_same put1 put1-life2
KEY=k-if-1 ask if1-life2 ann POST "$(jar a)/App.put" '{"coins":2}' -H "If-Match: $im"
said_same if1 if1-life2
KEY=k-take-big ask take-big-life2 cara POST "$(jar b)/App.take" '{"coins":1000}'
said_same take-big-again take-big-life2
KEY=k-app-1 ask app1-life2 ann POST /apps '{"readable_name":"second"}'
KEY=k-app-1 ask app1-body-life2 ann POST /apps '{"readable_name":"third"}' 
KEY=k-put-1 ask put1-body-life2 ann POST "$(jar a)/App.put" '{"coins":6}'
KEY=k-put-1 ask put1-person-life2 cara POST "$(jar a)/App.put" '{"coins":5}'
KEY=k-race ask race-life2 ann POST "$(jar c)/App.put" '{"coins":1}'
coins a 9b; coins b 9; coins c 9; coins d 9

echo "==== 10. the platform's log again, each case alone: another body, then another person, under one key ===="
KEY=k-z ask z1 ann POST /apps '{"readable_name":"z one"}'
KEY=k-z ask z2 ann POST /apps '{"readable_name":"z two"}'
KEY=k-z ask z1-again ann POST /apps '{"readable_name":"z one"}'
KEY=k-w ask w1 ann POST /apps '{"readable_name":"w one"}'
KEY=k-w ask w1-cara cara POST /apps '{"readable_name":"w one"}'
KEY=k-w ask w1-again ann POST /apps '{"readable_name":"w one"}'
KEY=k-w ask w1-cara-again cara POST /apps '{"readable_name":"w one"}'
echo "\$ kill -9 $last_pid"; kill -9 "$last_pid"; wait "$last_pid" 2>/dev/null

echo "==== 11. tools/first-run/run.sh itself, in a bucket of its own, for what its grants answer ===="
s3 -X PUT "$endpoint/first-run" >/dev/null
FIRST_RUN_PORT=$((port + 1)) PATH=$tools tools/first-run/run.sh "$base/first-run" "$endpoint" first-run "$base/secrets/keys" >"$base/out/first-run" 2>&1
echo "run.sh exit $?"
grep -A1 'grants\|App.close  # as cara\|fifth.*# as cara' "$base/out/first-run" | cut -c1-200

echo "---- each life's log, counted"
for f in "$base"/out/node-*.log; do echo "== ${f##*/}"; sed 's/t[0-9a-f]\{32\}-a[0-9a-f]\{32\}-/t…-a…-/g; s/[0-9a-f]\{64\}/<hash>/g' "$f" | sed 's/[0-9]\+/N/g' | sort | uniq -c | sort -rn | head -30; done
echo "run directory kept: $base"
