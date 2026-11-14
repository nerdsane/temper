#!/bin/bash
# A user's run of temper-serve: one counter app, HTTP from another process, a bucket server, files on disk, kill -9
# mid-burst, and a second life of the node started while the first still runs. Run from a checkout with temper-serve and
# temper-admission built.
# usage: use.sh <tally.qnt>
set -u
root=$(pwd)
app_text=$1
built=$root/target/debug
base=$HOME/user-kmoh/run-$(date -u +%H%M%S)
mkdir -p "$base"/{keys,secrets,s3data,out,stores,data1,data2,data3}
: >"$base/pids"
image=docker.io/chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0
name=user-kmoh-$$
trap 'for p in $(cat "$base/pids"); do kill -9 $p 2>/dev/null; done; docker rm -f "$name" >/dev/null 2>&1' EXIT
cp "$app_text" "$base/tally.qnt"
spec=$base/tally.qnt
echo "commit $(git log --oneline -1)"
echo "host $(hostname), load $(cut -d' ' -f1-3 /proc/loadavg), $(nproc) threads"
echo "run directory $base"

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
bucket=tally
s3() { curl -s --config "$base/secrets/curl.conf" -o /dev/null -w '%{http_code}' "$@"; }
echo ready >"$base/ready"
for _ in $(seq 1 60); do
    s3 -X PUT "$endpoint/$bucket" >/dev/null
    [ "$(s3 -T "$base/ready" "$endpoint/$bucket/ready")" = 200 ] && break
    sleep 1
done
[ "$(s3 -X DELETE "$endpoint/$bucket/ready")" = 204 ] || { echo "the bucket did not come up"; exit 2; }
# Under this machine's load a write right after the bucket starts can take seconds: wait until three in a row take under one.
quick=0
for i in $(seq 1 120); do
    t=$(curl -s --config "$base/secrets/curl.conf" -o /dev/null -w '%{time_total}' -T "$base/ready" "$endpoint/$bucket/settle-$i")
    case "$t" in 0.*) quick=$((quick + 1)) ;; *) quick=0 ;; esac
    [ "$quick" -ge 3 ] && break
    sleep 1
done
echo "the bucket's writes settled after $i tries"
echo "bucket $bucket at $endpoint, SeaweedFS by digest"

# ---- keys made for this run, as tools/first-run/run.sh makes them ----
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
keys=$base/keys
chmod 700 "$keys"
ulimit -n "$(ulimit -Hn)"
umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
operator=https://operator.user-kmoh.invalid/ site=https://site.user-kmoh.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" records subject-una >"$keys/una.token"
"$root/tools/first-run/node-keys.sh" "$keys"
for who in platform una; do printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$keys/$who.conf"; done
umask 022

# ---- a node is a process; a life is one start of it ----
lives=0
start_node() { # <tag> <port> <data> [more args]
    local tag=$1 port=$2 data=$3; shift 3
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$base/secrets/keys" --node "${node_id:-1}" --data "$data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --messaging ":$((port + 1))" --node-authority "$keys/node-authority.pem" \
        --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" "$@" >>"$base/out/node-$tag.log" 2>&1 &
    last_pid=$!
    echo "$last_pid" >>"$base/pids"
    echo "\$ temper-serve --listen :$port --node ${node_id:-1} --data ${data#$base/} ${*:+--app <the tally app>}   # life $tag, pid $last_pid"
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

# call <who> <port> <method> <path> <idempotency key> [body file] -> "code body" in $base/out/said-<key>, and printed
call() {
    local who=$1 port=$2 method=$3 path=$4 key=$5 body=${6:-/dev/null} args=()
    [ "$method" = POST ] && args=(-X POST -H "Idempotency-Key: $key" --data-binary "@$body")
    local code
    code=$(curl -sS --max-time 60 --config "$keys/$who.conf" -o "$base/out/body-$key" -w '%{http_code}' "${args[@]}" \
        "http://127.0.0.1:$port$path" 2>"$base/out/err-$key")
    printf '%s %s\n' "$code" "$(cat "$base/out/body-$key" 2>/dev/null)" >"$base/out/said-$key"
}
show() { echo "\$ curl -X $2 :$3$4  # as $1, key $5"; cat "$base/out/said-$5"; }
call_show() { call "$@"; show "$1" "$3" "$2" "$4" "$5"; }
field() { sed -n "s/.*\"$1\":\"\\{0,1\\}\\([^\",}]*\\).*/\\1/p" "$base/out/said-$2"; }
# a retry's receipt is the first one when its code, actor, position and bundle are; its mark is printed apart
receipt() { sed 's/,"mark":"[a-z]*"//; s/,"chain_head":"[0-9a-f]*"//' "$1"; }
same_receipt() { [ "$(receipt "$1")" = "$(receipt "$2")" ]; }
body() { printf '%s' "$1" >"$base/out/req-$2"; echo "$base/out/req-$2"; }

pA=$((40000 + RANDOM % 10000)) pB=$((50000 + RANDOM % 10000))
url_note() { echo "/apps/$app/tdata/Tally('$1')"; }

# ---- a first life with no app: a tenant, its issuer, an app ----
start_node A1 "$pA" "$base/data1" || exit 1
call_show platform "$pA" POST /tenants t1 "$(body '{}' t1)"
tenant=$(field tenant t1)
call_show platform "$pA" POST "/tenants/$tenant/issuers" t2 "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}" t2)"
call_show una "$pA" POST /apps t3 "$(body '{"readable_name":"tallies"}' t3)"
app=$(field app t3)
[ -n "$app" ] || { echo "no app"; exit 1; }
width() { printf '%32s' "$1" | tr ' ' 0; }
prefix="t$(width "$tenant")-a$(width "$app")-"
store=$base/stores/$prefix
echo "\$ temper-admission --bundle tally.qnt --store <the app's store>"
PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$store" | tee "$base/out/admission"
echo "exit ${PIPESTATUS[0]}"
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || exit 1
serving=(--app "$prefix" "$hash" "$store/$hash")
echo "\$ kill -9 $last_pid"; kill -9 "$last_pid"; wait "$last_pid" 2>/dev/null

# ---- the node again, told of the app; the owner deploys ----
start_node A2 "$pA" "$base/data1" "${serving[@]}" || exit 1
call_show una "$pA" POST "/apps/$app/bundles" deploy "$spec"

# ==== 1. one after another, and a retry ====
echo "==== 1. twenty bumps one after another, then key one-5 again ===="
call_show una "$pA" POST "$(url_note one)/App.open" one-open "$(body '{"label":"one"}' one-open)"
for i in $(seq 1 20); do call una "$pA" POST "$(url_note one)/App.bump" "one-$i" "$(body '{}' one-$i)"; done
echo "answers: $(for i in $(seq 1 20); do printf '%s@%s ' "$(cut -d' ' -f1 "$base/out/said-one-$i")" "$(field position one-$i)"; done)"
call_show una "$pA" GET "$(url_note one)" one-read1
first5=$(cat "$base/out/said-one-5")
call una "$pA" POST "$(url_note one)/App.bump" one-5 "$(body '{}' one-5)"; show una POST "$pA" "$(url_note one)/App.bump" one-5
echo "$first5" >"$base/out/first-one-5"; same_receipt "$base/out/first-one-5" "$base/out/said-one-5" && echo "same receipt as the first, but its mark: yes" || echo "same receipt as the first: NO, first was $first5"
call_show una "$pA" GET "$(url_note one)" one-read2

# ==== 2. kill -9 in the middle of a burst ====
echo "==== 2. forty bumps at once, kill -9 once five are answered, a new life, then every key again ===="
call_show una "$pA" POST "$(url_note two)/App.open" two-open "$(body '{"label":"two"}' two-open)"
for i in $(seq 1 40); do body '{}' "two-$i" >/dev/null; done
burst=()
for i in $(seq 1 40); do call una "$pA" POST "$(url_note two)/App.bump" "two-$i" "$base/out/req-two-$i" & burst+=($!); done
for _ in $(seq 1 300); do
    [ "$(cat "$base"/out/said-two-* 2>/dev/null | grep -c '^200')" -ge 5 ] && break
    sleep 0.1
done
echo "\$ kill -9 $last_pid   # once five answers were back"; kill -9 "$last_pid"
wait "${burst[@]}" 2>/dev/null; wait "$last_pid" 2>/dev/null
ok=0; for i in $(seq 1 40); do [ "$(cut -d' ' -f1 "$base/out/said-two-$i")" = 200 ] && ok=$((ok + 1)); done
echo "before the kill: $ok of 40 answered 200; the rest: $(for i in $(seq 1 40); do c=$(cut -d' ' -f1 "$base/out/said-two-$i"); [ "$c" = 200 ] || printf '%s ' "$c"; done)"
echo "answered: $(for i in $(seq 1 40); do [ "$(cut -d' ' -f1 "$base/out/said-two-$i")" = 200 ] && printf 'two-%s@%s ' "$i" "$(field position two-$i)"; done)"
for i in $(seq 1 40); do cp "$base/out/said-two-$i" "$base/out/first-two-$i"; done
start_node A3 "$pA" "$base/data1" "${serving[@]}" || exit 1
call_show una "$pA" GET "$(url_note two)" two-read1
for i in $(seq 1 40); do call una "$pA" POST "$(url_note two)/App.bump" "two-$i" "$base/out/req-two-$i"; done
same=0 differ=""
for i in $(seq 1 40); do
    if [ "$(cut -d' ' -f1 "$base/out/first-two-$i")" = 200 ]; then
        same_receipt "$base/out/first-two-$i" "$base/out/said-two-$i" && same=$((same + 1)) || differ="$differ two-$i"
    fi
done
echo "again, every key: $(for i in $(seq 1 40); do printf '%s@%s:%s ' "$(cut -d' ' -f1 "$base/out/said-two-$i")" "$(field position two-$i)" "$(field mark two-$i)"; done)"
echo "of the $ok answered before the kill, $same gave the same receipt again${differ:+; not:$differ}"
call_show una "$pA" GET "$(url_note two)" two-read2
call una "$pA" POST "$(url_note one)/App.bump" one-5 "$(body '{}' one-5)"; show una POST "$pA" "$(url_note one)/App.bump" one-5
same_receipt "$base/out/first-one-5" "$base/out/said-one-5" && echo "one-5 in a later life, same receipt as the first, but its mark: yes" || echo "one-5 in a later life, same receipt as the first: NO"
call_show una "$pA" GET "$(url_note one)" one-read3

# ==== 3. a new life starts while the old one still runs ====
echo "==== 3. node 2, on its own disk and port, while node 1 (life A3) still runs ===="
call_show una "$pA" POST "$(url_note three)/App.open" three-open "$(body '{"label":"three"}' three-open)"
lifeA=$last_pid
node_id=2 start_node B1 "$pB" "$base/data2" "${serving[@]}" || exit 1
lifeB=$last_pid
for i in $(seq 1 10); do
    call una "$pA" POST "$(url_note three)/App.bump" "three-a$i" "$(body '{}' three-a$i)"
    call una "$pB" POST "$(url_note three)/App.bump" "three-b$i" "$(body '{}' three-b$i)"
done
echo "taking turns, A3 then B1: $(for i in $(seq 1 10); do printf 'a%s=%s@%s b%s=%s@%s ' "$i" "$(cut -d' ' -f1 "$base/out/said-three-a$i")" "$(field position three-a$i)" "$i" "$(cut -d' ' -f1 "$base/out/said-three-b$i")" "$(field position three-b$i)"; done)"
echo "what came back other than 200, by kind: $(for k in $(seq 1 10); do for s in a b; do grep -q '^200' "$base/out/said-three-$s$k" || printf '%s|%s\n' "$(cut -c1-120 "$base/out/said-three-$s$k")" "$(cut -c1-120 "$base/out/err-three-$s$k")"; done; done | sort | uniq -c | tr '\n' ';')"
echo "after the turns: life A3 $(kill -0 $lifeA 2>/dev/null && echo running || echo gone), life B1 $(kill -0 $lifeB 2>/dev/null && echo running || echo gone)"
burst=()
for i in $(seq 1 20); do
    body '{}' "three-ca$i" >/dev/null; body '{}' "three-cb$i" >/dev/null
    call una "$pA" POST "$(url_note three)/App.bump" "three-ca$i" "$base/out/req-three-ca$i" & burst+=($!)
    call una "$pB" POST "$(url_note three)/App.bump" "three-cb$i" "$base/out/req-three-cb$i" & burst+=($!)
done
wait "${burst[@]}"
echo "at once, from both: $(for i in $(seq 1 20); do printf 'ca%s=%s@%s cb%s=%s@%s ' "$i" "$(cut -d' ' -f1 "$base/out/said-three-ca$i")" "$(field position three-ca$i)" "$i" "$(cut -d' ' -f1 "$base/out/said-three-cb$i")" "$(field position three-cb$i)"; done)"
echo "what came back other than 200, by kind: $(for k in $(seq 1 20); do for t in ca cb; do grep -q '^200' "$base/out/said-three-$t$k" || printf '%s|%s\n' "$(cut -c1-120 "$base/out/said-three-$t$k")" "$(cut -c1-120 "$base/out/err-three-$t$k")"; done; done | sort | uniq -c | tr '\n' ';')"
echo "after the burst: life A3 $(kill -0 $lifeA 2>/dev/null && echo running || echo gone), life B1 $(kill -0 $lifeB 2>/dev/null && echo running || echo gone)"
call_show una "$pA" GET "$(url_note three)" three-readA
call_show una "$pB" GET "$(url_note three)" three-readB
keys3=(); for i in $(seq 1 10); do keys3+=("three-a$i" "three-b$i"); done; for i in $(seq 1 20); do keys3+=("three-ca$i" "three-cb$i"); done
answered3=0; : >"$base/out/positions3"
for k in "${keys3[@]}"; do
    cp "$base/out/said-$k" "$base/out/first-$k"
    if grep -q '^200' "$base/out/said-$k"; then answered3=$((answered3 + 1)); echo "$(field position "$k") $k" >>"$base/out/positions3"; fi
done
echo "answered 200: $answered3 of ${#keys3[@]}; a position answered twice: $(cut -d' ' -f1 "$base/out/positions3" | sort | uniq -d | tr '\n' ' ')"
echo "\$ kill -9 $lifeA $lifeB"; kill -9 "$lifeA" "$lifeB"; wait "$lifeA" "$lifeB" 2>/dev/null

# ---- one life, on a disk of its own, so all it knows is the bucket ----
start_node C1 "$pA" "$base/data3" "${serving[@]}" || exit 1
call_show una "$pA" GET "$(url_note three)" three-readC
lost=""
for k in "${keys3[@]}"; do call una "$pA" POST "$(url_note three)/App.bump" "$k" "$base/out/req-$k"; done
same=0 differ=""
for k in "${keys3[@]}"; do
    if grep -q '^200' "$base/out/first-$k"; then same_receipt "$base/out/first-$k" "$base/out/said-$k" && same=$((same + 1)) || differ="$differ $k"; fi
done
echo "every key again on life C1: $(for k in "${keys3[@]}"; do printf '%s=%s@%s:%s ' "${k#three-}" "$(cut -d' ' -f1 "$base/out/said-$k")" "$(field position $k)" "$(field mark $k)"; done)"
echo "of the $answered3 answered 200 by A3 or B1, $same gave the same receipt again${differ:+; not:$differ}"
for k in $differ; do echo "  $k first: $(cut -c1-200 "$base/out/first-$k")"; echo "  $k again: $(cut -c1-200 "$base/out/said-$k")"; done
call_show una "$pA" GET "$(url_note three)" three-readC2
call_show una "$pA" GET "$(url_note one)" one-readC
call_show una "$pA" GET "$(url_note two)" two-readC

# ---- what the bucket holds of the three tallies ----
echo "---- the bucket, keys under each tally actor, by its second part"
curl -s --config "$base/secrets/curl.conf" "$endpoint/$bucket?list-type=2&prefix=actors/&max-keys=1000" >"$base/out/listing"
grep -o '<Key>[^<]*</Key>' "$base/out/listing" | sed 's/<\/*Key>//g' | grep -- '-Tally-' | sed 's/t[0-9a-f]*-a[0-9a-f]*-/t…-a…-/' | awk -F/ '{print $1"/"$2"/"$3}' | sort | uniq -c
grep -q '<IsTruncated>true' "$base/out/listing" && echo "(the listing was cut at 1000 keys)"
echo "---- each life's log, its serve: and node: lines, counted"
for f in "$base"/out/node-*.log; do echo "== ${f##*/}"; sed 's/t[0-9a-f]\{32\}-a[0-9a-f]\{32\}-/t…-a…-/g; s/[0-9a-f]\{64\}/<hash>/g' "$f" | sed 's/[0-9]\+/N/g' | sort | uniq -c | sort -rn | head -25; done
echo "run directory kept: $base"
