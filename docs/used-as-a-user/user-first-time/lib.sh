export PATH=$HOME/.cargo/bin:$HOME/opt/bin:$PATH
# A user's own shell helpers, from what tools/first-run/run.sh shows. The curl program, from another process. Keys never print.
root=$HOME/wt/user-first-time
run=${RUN:-$HOME/ufu/run2}
built=$root/target/debug
port=${PORT:-28090}
url=http://127.0.0.1:$port
endpoint=http://127.0.0.1:28333
bucket=$(cat "$run/bucket-name" 2>/dev/null || echo shelf-run3)
keys=$run/keys
token="python3 -I $root/tools/first-run/token.py"
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
mkdir -p "$keys" "$run/data" "$run/out" "$run/stores" "$run/apps"
chmod 700 "$keys"
n_file=$run/out/n
call() { # <who> <method> <path> [file holding the body] [idempotency key]
  local who=$1 method=$2 path=$3 body=${4:-} key=${5:-} conf="$keys/curl.conf" args=() n
  n=$(( $(cat "$n_file" 2>/dev/null || echo 0) + 1 )); echo "$n" > "$n_file"
  { [ "$who" = none ] || printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")"; } >"$conf"
  if [ "$method" = POST ]; then
    args=(-X POST -H "Idempotency-Key: ${key:-ufu2-$n}" --data-binary "@${body:-/dev/null}")
  fi
  local s; s=$(date +%s)
  code=$(curl -sS -g --max-time ${MAXT:-120} --config "$conf" -o "$run/out/said" -w '%{http_code}' "${args[@]}" "$url$path" 2>"$run/out/curl.err") || code="$code (curl: $(cut -c1-120 "$run/out/curl.err"))"
  local took=$(( $(date +%s) - s ))
  local shown=; case "$body" in "") ;; */out/body) shown=" $(head -c 200 "$body")";; *) shown=" <$(basename "$body")>";; esac
  echo "\$ curl -X $method $(printf '%s' "$path" | sed -E 's/(.{90}).{40,}(.{12})$/\1...\2/')$shown  # as $who${key:+, key $key}"
  echo "$code $(head -c ${CUT:-1500} "$run/out/said")$( [ "$took" -ge 3 ] && echo "   [${took}s]")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$run/out/said"; }
body() { printf '%s' "$1" >"$run/out/body"; echo "$run/out/body"; }
width() { printf '%32s' "$1" | tr ' ' 0; }
start_node() { # [--app ...]
  ulimit -n "$(ulimit -Hn)"
  [ -s "$keys/node.pem" ] || "$root/tools/first-run/node-keys.sh" "$keys"
  setsid nohup "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
    --bucket-keys "$run/secrets/bucket-keys" --node 1 --data "$run/data" --root-key "$keys/root" \
    --platform-issuer "$keys/operator-issuer" --messaging :0 --node-authority "$keys/node-authority.pem" --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" \
    "$@" >>"$run/out/node.log" 2>&1 </dev/null &
  echo $! > "$run/out/node.pid"
}
wait_for_life() { # <how many listening lines>
  local i
  for i in $(seq 1 900); do
    [ "$(grep -c 'listening on' "$run/out/node.log")" -ge "$1" ] && return 0
    kill -0 "$(cat "$run/out/node.pid")" 2>/dev/null || return 1
    sleep 0.2
  done
  return 1
}
# The node's start probes the bucket, and on a host at load 60-90 a probe's deadline can pass: start again, saying so.
up() { # [--app ...]
  local a lives
  for a in $(seq 1 20); do
    lives=$(cat "$run/out/node.log" 2>/dev/null | grep -c "listening on")
    start_node "$@"
    if wait_for_life $((lives+1)); then echo "\$ temper-serve --listen :$port ... --node 1 $(printf '%s ' "$@" | sed -E "s|$run|<run>|g; s/([0-9a-f]{8})[0-9a-f]{56}/\1../g")  # up on start $a"; return 0; fi
    echo "   start $a ended: $(grep 'node: stopped' "$run/out/node.log" | tail -1 | cut -c1-160)"
  done
  return 1
}
stop_node() { local p; p=$(cat "$run/out/node.pid" 2>/dev/null) || return 0; echo "\$ kill -9 <node>"; kill -9 "$p" 2>/dev/null; sleep 1; }
admit() { # <spec file> <store dir>
  echo "\$ temper-admission --bundle $(basename "$1") --store <the app's store>"
  local s; s=$(date +%s)
  PATH=$tools "$built/temper-admission" --bundle "$1" --store "$2" > "$run/out/admission" 2>&1
  local c=$?
  sed -E "s|$run|<run>|g" "$run/out/admission" | cut -c1-${CUT:-600}
  echo "exit $c, after $(( $(date +%s) - s ))s"
  local h; h=$(sed -n 's/^admission: [a-z]* \([0-9a-f]\{64\}\).*/\1/p' "$run/out/admission")
  [ -n "$h" ] && grep -hE '^(refused-at|rule |step-not-run|not-run)' "$2/$h/"*.verdict 2>/dev/null | sed 's/^/   verdict: /' | cut -c1-300
  echo "$h" > "$run/out/last-hash"
}
