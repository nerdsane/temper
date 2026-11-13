#!/bin/bash
# An app installed from a local git directory through an app source (decision 190), as checks/44-serve-app-source reads it:
# tools/first-run/source.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys>. From a checkout with
# temper-serve, temper-admission, temper-seeds and temper-source built. Bucket, admission, source and node are separate
# processes, and the node starts with no --app. Every key is made here, for this run, and nothing prints one.
#
# temper-source pins main of a bare git directory to its commit and says that commit's bundle; admission runs on those
# bytes; main then moves to another commit, and a replace ref puts main's new tree in place of the pinned commit's. The
# bytes go to the one bundle route twice, with the hash the source claimed for them in x-temper-claimed-bundle: first
# naming the moved main's hash, then the pinned one's.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4
built=${CARGO_TARGET_DIR:-$root/target}/debug
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:$PATH
token="python3 -I $root/tools/first-run/token.py"
plain=$root/docs/first-run/spec.qnt
moved_to=$root/docs/first-run/notes-signed.qnt
port=${FIRST_RUN_PORT:-18080}
url=http://127.0.0.1:$port
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores" "$base/git"
ulimit -n "$(ulimit -Hn)"
keys=$base/keys
chmod 700 "$keys"
pid=
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_COMMON_DIR GIT_ALTERNATE_OBJECT_DIRECTORIES
# The author's git: no settings of this machine's, so nothing signs or runs a hook.
g() { GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 git -c user.name=first-run -c user.email=first-run@first-run.invalid "$@"; }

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
call() { # <who> <method> <path> [file holding the body] [the hash it claims for the body]
    local who=$1 method=$2 path=$3 body=${4:-} claimed=${5:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: source-run-$n" --data-binary "@${body:-/dev/null}")
    fi
    [ -z "$claimed" ] || args+=(-H "x-temper-claimed-bundle: $claimed")
    code=$(curl -sS --max-time 120 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path${claimed:+ claiming $claimed}  # as $who"
    echo "$code $(cat "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }
width() { printf '%32s' "$1" | tr ' ' 0; }
# What the source resolves, printed as `$ temper-source ...` and then what it said and how it ended.
# It says the bundle's bytes in hex, which go to the file named here as they were, and what else it says is printed.
resolve() { # <version> <file the bundle goes to>
    echo "\$ temper-source $base/git/notes.git $1 app $2"
    "$built/temper-source" "$base/git/notes.git" "$1" app >"$base/out/source.said"
    local code=$?
    sed -n 's/^source: bundle //p' "$base/out/source.said" |
        python3 -I -c 'import sys; sys.stdout.buffer.write(bytes.fromhex(sys.stdin.read().strip()))' >"$2"
    grep -v '^source: bundle ' "$base/out/source.said"
    echo "exit $code"
}
claim_of() { sed -n 's/^source: claimed \([0-9a-f]*\)$/\1/p' "$base/out/$1"; }

# ---- a tenant, its issuer and an app ----
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill -9 "$pid"; exit 1; }
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
call ann POST /apps "$(body '{"readable_name":"notes"}')"
app=$(said app)
[ -n "$app" ] || { echo "no app"; kill -9 "$pid"; exit 1; }
prefix="t$(width "$tenant")-a$(width "$app")-"

# ---- the app's author keeps it in git: a bare directory, whose main holds the bundle under app/ ----
g init -q -b main "$base/git/work"
mkdir -p "$base/git/work/app"
cp "$plain" "$base/git/work/app/spec.qnt"
g -C "$base/git/work" add app
g -C "$base/git/work" commit -q -m "the first version"
g clone -q --bare "$base/git/work" "$base/git/notes.git"

# ---- the source pins main, admission runs on what it wrote, and then main moves ----
resolve main "$base/out/pinned.bundle" | tee "$base/out/pinned"
pinned=$(sed -n 's/^source: pinned git [^ ]* app \([0-9a-f]*\)$/\1/p' "$base/out/pinned")
claimed=$(claim_of pinned)
store=$base/stores/$prefix
echo "\$ temper-admission --bundle $base/out/pinned.bundle --store $store"
PATH=$tools "$built/temper-admission" --bundle "$base/out/pinned.bundle" --store "$store" | tee "$base/out/admission"
echo "exit ${PIPESTATUS[0]}"
cp "$moved_to" "$base/git/work/app/spec.qnt"
g -C "$base/git/work" commit -q -a -m "a later version"
g -C "$base/git/work" push -q "$base/git/notes.git" main:main
echo "\$ main moved to $(g -C "$base/git/notes.git" rev-parse main)"
resolve main "$base/out/moved.bundle" | tee "$base/out/moved"
resolve "${pinned:-none}" "$base/out/again.bundle" | tee "$base/out/again"
resolve no-such-branch "$base/out/none.bundle"
# A replace ref in the git directory puts main's new tree in place of the pinned commit's: git reads it in place of the
# original unless told not to, so the source must not read it.
g -C "$base/git/notes.git" replace "${pinned:-none}^{tree}" "main^{tree}"
echo "\$ the pinned commit's tree replaced by main's: $(g -C "$base/git/notes.git" replace --list | tr '\n' ' ')"
resolve "${pinned:-none}" "$base/out/replaced.bundle" | tee "$base/out/replaced"

# ---- the pinned bytes, claiming the moved main's hash, then their own ----
call platform GET "/status/$app"
call ann POST "/apps/$app/bundles" "$base/out/pinned.bundle" "$(claim_of moved)"
call platform GET "/status/$app"
call ann POST "/apps/$app/bundles" "$base/out/pinned.bundle" "$claimed"
# The platform gives the app's maker its `owner` role, as UniKon's control plane gives each installer, through the
# platform's grant route, which the library's built-in statements permit (S-POLICY-09, decision 192 (d)).
call platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
record="/apps/$app/tdata/Note('first')"
for _ in $(seq 1 50); do
    call ann POST "$record/App.write" "$(body '{"says":"installed from git"}')" >"$base/out/write"
    case "$(sed -n 2p "$base/out/write")" in 200\ *) break ;; esac
    sleep 0.2
done
cat "$base/out/write"
call ann GET "$record"
call platform GET "/status/$app"

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf"
echo "pinned ${pinned:-none} as ${claimed:-none}"
