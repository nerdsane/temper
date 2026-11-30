#!/bin/bash
# What user-big-app drives a running node with, written from docs/FIRST-RUN.md and tools/first-run/run.sh. Source it on a workspace from
# the checkout that built temper-serve and temper-admission: `base` is this run's directory. Keys are made here and never printed.
set -u
root=${root:-$HOME/wt/user-big-app}
built=${built:-$root/target/debug}
tok="python3 -I $root/tools/first-run/token.py"
image=docker.io/chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores" "$base/s3"
chmod 700 "$base/keys"
ulimit -n "$(ulimit -Hn)"
tools=$HOME/opt/solvers:$(cd "$root" && dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
log=$base/out/transcript

now() { date +%s.%N; }
took() { awk -v a="$1" -v b="$(now)" 'BEGIN{printf "%.2f", b-a}'; }
note() { echo "$*" | tee -a "$log"; }

start_bucket() { # <docker name> <port>
    bucket_name=$1 s3_port=$2
    (umask 077
        { openssl rand -hex 12; openssl rand -hex 24; } >"$base/keys/bucket"
        { read -r access; read -r secret; } <"$base/keys/bucket"
        printf '{"identities":[{"name":"run","credentials":[{"accessKey":"%s","secretKey":"%s"}],"actions":["Admin","Read","Write","List"]}]}' "$access" "$secret" >"$base/keys/s3.json"
        printf 'user = "%s:%s"\naws-sigv4 = "aws:amz:us-east-1:s3"\n' "$access" "$secret" >"$base/keys/s3curl.conf")
    docker rm -f "$bucket_name" >/dev/null 2>&1
    docker run -d --name "$bucket_name" --user "$(id -u):$(id -g)" -p "127.0.0.1:$s3_port:8333" -v "$base/s3:/data" \
        -v "$base/keys/s3.json:/s3.json:ro" "$image" server -dir=/data -s3 -s3.config=/s3.json -s3.port=8333 \
        -volume.max=50 -master.volumeSizeLimitMB=128 >/dev/null
    endpoint=http://127.0.0.1:$s3_port
    echo ready >"$base/out/ready"
    for _ in $(seq 1 120); do
        curl -s --config "$base/keys/s3curl.conf" -o /dev/null -X PUT "$endpoint/run"
        [ "$(curl -s --config "$base/keys/s3curl.conf" -o /dev/null -w '%{http_code}' -T "$base/out/ready" "$endpoint/run/ready")" = 200 ] && break
        sleep 1
    done
    curl -s --config "$base/keys/s3curl.conf" -o /dev/null -X DELETE "$endpoint/run/ready"
    note "bucket up on $endpoint"
}
make_people() {
    (umask 077
        openssl rand -hex 32 >"$base/keys/root"
        read -r ox oy < <($tok key "$base/keys/operator.pem")
        read -r sx sy < <($tok key "$base/keys/site.pem")
        operator=https://operator.shop.invalid/ site=https://site.shop.invalid/
        printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$base/keys/operator-issuer"
        printf '%s %s\n' "$sx" "$sy" >"$base/keys/site.pub"
        $tok sign "$base/keys/operator.pem" k1 "$operator" platform operator >"$base/keys/platform.token"
        $tok sign "$base/keys/site.pem" k1 "$site" shop subject-owner >"$base/keys/owner.token"
        $tok sign "$base/keys/site.pem" k1 "$site" shop subject-mech >"$base/keys/mech.token"
        $tok sign "$base/keys/site.pem" k1 "$site" shop subject-owner shop-agent >"$base/keys/agent.token"
        "$root/tools/first-run/node-keys.sh" "$base/keys")
    site=https://site.shop.invalid/
}
start_node() { # [--app ...]. An operator's retry: under this load the bucket's start probe can lose its deadline, and the node stops.
    local attempt t
    for attempt in 1 2 3 4 5; do
        "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket run \
            --bucket-keys "$base/keys/bucket" --node 1 --data "$base/data" --root-key "$base/keys/root" \
            --platform-issuer "$base/keys/operator-issuer" --messaging ":$((port + 1))" \
            --node-authority "$base/keys/node-authority.pem" --node-certificate "$base/keys/node.pem" \
            --node-key "$base/keys/node-key.pem" "$@" >>"$base/out/node.log" 2>&1 &
        pid=$!
        t=$(now)
        lives=$((${lives:-0} + 1))
        for _ in $(seq 1 3000); do
            [ "$(grep -c 'listening on' "$base/out/node.log")" -ge "$lives" ] && { note "node life $lives up in $(took "$t")s, pid $pid"; return 0; }
            kill -0 "$pid" 2>/dev/null || break
            sleep 0.1
        done
        lives=$((lives - 1))
        note "the node's start $attempt ended after $(took "$t")s: $(tail -n 1 "$base/out/node.log" | cut -c1-200)"
        stop_node
    done
    return 1
}
stop_node() { [ -n "${pid:-}" ] && kill -9 "$pid" 2>/dev/null; wait "${pid:-}" 2>/dev/null; pid=; }
n=$((RANDOM * 1000))
call() { # <who> <method> <path> [body text]
    local who=$1 method=$2 path=$3 body=${4:-} conf="$base/keys/curl.conf" args=()
    n=$((n + 1))
    { [ "$who" = none ] || printf 'header = "Authorization: Bearer %s"\n' "$(cat "$base/keys/$who.token")"; } >"$conf"
    if [ "$method" = POST ]; then
        printf '%s' "$body" >"$base/out/body"
        args=(-X POST -H "Idempotency-Key: ${key_prefix:-k}-$n" --data-binary "@$base/out/body")
    fi
    local t=$(now)
    code=$(curl -sS --max-time "${call_limit:-120}" --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "http://127.0.0.1:$port$path")
    note "\$ $method $path  # as $who ${body:+body $body}"
    note "$code ($(took "$t")s) $(cat "$base/out/said")"
}
callf() { # <who> POST <path> <file>
    local who=$1 path=$3 file=$4 conf="$base/keys/curl.conf"
    n=$((n + 1))
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$base/keys/$who.token")" >"$conf"
    local t=$(now)
    code=$(curl -sS --max-time "${call_limit:-120}" --config "$conf" -o "$base/out/said" -w '%{http_code}' -X POST -H "Idempotency-Key: ${key_prefix:-k}-$n" --data-binary "@$file" "http://127.0.0.1:$port$path")
    note "\$ POST $path  # as $who, the file $(basename "$file")"
    note "$code ($(took "$t")s) $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
width() { printf '%32s' "$1" | tr ' ' 0; }
