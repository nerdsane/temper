#!/bin/bash
# A new version of a deployed app, on a running node, as checks/44-serve-evolves reads it: tools/first-run/evolve.sh <run
# directory> <bucket endpoint> <bucket name> <file of the bucket's keys>. From a checkout with temper-serve,
# temper-admission, temper-seeds and temper-check built. Bucket, admission and node are separate processes. Every key is
# made here, for this run, and nothing prints one.
#
# The owner deploys docs/first-run/spec.qnt and stores a note under it. Then each later version goes as an author's tool
# sends one: its marked part written by the production generator, and a bundle of files holding its spec and a `parent` file
# naming the version it replaces by its hash (S-EVOLVE-08). Admission is given that bundle with the files of the
# version it replaces beside it, under `parent/`, as that version was proposed. The additive version goes over HTTP as
# that very file, `parent/` and all, which the node takes the bundle alone from, and each later one as the bundle alone.
# notes-signed.qnt adds a move and is admitted and deployed, and the stored note takes that move. A version whose evidence
# is another version's files, and one given none, are refused by admission. A version admitted over the first, proposed
# while the second is served, and the additive version admitted as a first version, naming no parent, are refused at
# their route, since each verdict is over another version. Then each version goes over the one served, and admission
# admits what it changes and writes that in its verdict (Rita, 27 Nov 2026: agents edit apps freely, approval comes later):
# notes-tagged.qnt gives each note a field the stored one lacks, notes-reopened.qnt adds a move off a status the version
# before it left final, notes-rewritten.qnt changes write's guard, and each is deployed and taken up. notes-split.qnt, two
# concerns over the first, goes over a first version in an app of its own, since the notes app has moved on from the first.
# A status read after each says what the app serves.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4
built=${CARGO_TARGET_DIR:-$root/target}/debug
# What the crates fill.rs links depend on: under the build directory a runner names (CARGO_BUILD_BUILD_DIR), where cargo
# keeps every crate's own output, and only each package asked for is copied up beside the target's debug directory.
deps=${CARGO_BUILD_BUILD_DIR:-${CARGO_TARGET_DIR:-$root/target}}/debug/deps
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

# ---- the author's tool: each later version's marked part, by the production generator ----
rustc --edition 2024 -o "$base/fill" -L "dependency=$deps" --extern "temper_check=$built/libtemper_check.rlib" \
    --extern "temper_ir=$built/libtemper_ir.rlib" "$root/checks/authoring-pilot/fill.rs" || exit 1
for later in notes-signed notes-tagged notes-reopened notes-split notes-rewritten; do
    "$base/fill" "$root/docs/first-run/$later.qnt" "$base/out/$later.qnt" "$base/out/$later.read" || exit 1
    echo "\$ fill docs/first-run/$later.qnt  # the loader read: $(cat "$base/out/$later.read")"
done
# The additive version again, a comment apart each time, so each is a bundle of its own.
for variant in unparented evidence-of-another no-evidence over-the-first; do
    { echo "// the same version: $variant"; cat "$base/out/notes-signed.qnt"; } >"$base/out/notes-signed-$variant.qnt"
done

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
admit() { # <name it is shown by> <what admission is given>
    echo "\$ temper-admission --bundle $1 --store stores/$prefix"
    PATH=$tools "$built/temper-admission" --bundle "$2" --store "$base/stores/$prefix" | sed "s#$base/##g" |
        tee "$base/out/admission"
    echo "exit ${PIPESTATUS[0]}"
}
# Files as a bundle of several holds them, as temper_check::gate::bundle_of_files writes them: each after a line with its
# length in bytes and its path, given here in the order of their paths.
bundle_of() { # <where it goes> then <path> <file> for each file
    local out=$1
    shift
    : >"$out"
    while [ $# -gt 0 ]; do
        printf '%s %s\n' "$(wc -c <"$2" | tr -d ' ')" "$1" >>"$out"
        cat "$2" >>"$out"
        printf '\n' >>"$out"
        shift 2
    done
}
# A hash as a `parent` file holds it.
hash_file() { printf '%s' "$1" >"$2"; echo "$2"; }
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
# The platform gives the app's maker its `owner` role, as UniKon's control plane gives each installer, through the
# platform's grant route, which the library's built-in statements permit (S-POLICY-09, decision 192 (d)).
call platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
follow "/status/$app" "${first_at:-0}"
call ann POST "$record/App.write" "$(body '{"says":"stored under the first version"}')"
call ann POST "$record/App.sign" "$(body '{"says":"no first version signs"}')"

# ---- an additive version over it: admitted against the version it replaces, deployed, and taken up ----
over_first=$(hash_file "$first_hash" "$base/out/parent-first")
bundle_of "$base/out/signed.input" parent "$over_first" parent/spec.qnt "$first" spec.qnt "$base/out/notes-signed.qnt"
admit notes-signed.input "$base/out/signed.input"
call ann POST "/apps/$app/bundles" "$base/out/signed.input"
second_hash=$(said bundle) second_at=$(number position)
echo "second version: ${second_hash:-none} at ${second_at:-none}"
follow "/status/$app" "${second_at:-0}"
call ann POST "$record/App.sign" "$(body '{"says":"signed under the second version"}')"
call ann GET "$record"
over_second=$(hash_file "${second_hash:-$first_hash}" "$base/out/parent-second")

# ---- a version over the second whose evidence is the first version's files: refused ----
bundle_of "$base/out/other.bundle" parent "$over_second" spec.qnt "$base/out/notes-signed-evidence-of-another.qnt"
bundle_of "$base/out/other.input" parent "$over_second" parent/spec.qnt "$first" \
    spec.qnt "$base/out/notes-signed-evidence-of-another.qnt"
admit evidence-of-another.input "$base/out/other.input"
call ann POST "/apps/$app/bundles" "$base/out/other.bundle"
call platform GET "/status/$app"
echo "\$ the status after the version with another's evidence names $(said bundle)"

# ---- a version over the second given no evidence of it: refused ----
bundle_of "$base/out/bare.bundle" parent "$over_second" spec.qnt "$base/out/notes-signed-no-evidence.qnt"
admit no-evidence.bundle "$base/out/bare.bundle"
call ann POST "/apps/$app/bundles" "$base/out/bare.bundle"
call platform GET "/status/$app"
echo "\$ the status after the version with no evidence names $(said bundle)"

# ---- a version admitted over the first, proposed while the second is served: its verdict is over another version ----
bundle_of "$base/out/stale.bundle" parent "$over_first" spec.qnt "$base/out/notes-signed-over-the-first.qnt"
bundle_of "$base/out/stale.input" parent "$over_first" parent/spec.qnt "$first" \
    spec.qnt "$base/out/notes-signed-over-the-first.qnt"
admit over-the-first.input "$base/out/stale.input"
call ann POST "/apps/$app/bundles" "$base/out/stale.bundle"
call platform GET "/status/$app"
echo "\$ the status after the version over the first names $(said bundle)"

# ---- the additive version as a first version, naming no parent: compared with nothing, refused at its route ----
admit notes-signed-unparented.qnt "$base/out/notes-signed-unparented.qnt"
call ann POST "/apps/$app/bundles" "$base/out/notes-signed-unparented.qnt"
call platform GET "/status/$app"
echo "\$ the status after the version compared with nothing names $(said bundle)"

# ---- from here each version is over the one served (Rita, 27 Nov 2026: agents edit apps freely, approval comes later):
# admission admits what a version changes and writes it in the verdict, and the node deploys it and takes it up ----

# ---- a version over the second whose stored note would strand: admitted, deployed and served ----
bundle_of "$base/out/tagged.bundle" parent "$over_second" spec.qnt "$base/out/notes-tagged.qnt"
bundle_of "$base/out/tagged.input" parent "$over_second" parent/parent "$over_first" \
    parent/spec.qnt "$base/out/notes-signed.qnt" spec.qnt "$base/out/notes-tagged.qnt"
admit notes-tagged.input "$base/out/tagged.input"
call ann POST "/apps/$app/bundles" "$base/out/tagged.bundle"
tagged_hash=$(said bundle) tagged_at=$(number position)
echo "stranding version: ${tagged_hash:-none} at ${tagged_at:-none}"
follow "/status/$app" "${tagged_at:-0}"
echo "\$ the status after the stranding version names $(said bundle)"
over_tagged=$(hash_file "${tagged_hash:-$second_hash}" "$base/out/parent-tagged")

# ---- a version over the stranding one with a move off a status it left final: admitted, deployed and served ----
bundle_of "$base/out/reopened.bundle" parent "$over_tagged" spec.qnt "$base/out/notes-reopened.qnt"
bundle_of "$base/out/reopened.input" parent "$over_tagged" parent/parent "$over_second" \
    parent/spec.qnt "$base/out/notes-tagged.qnt" spec.qnt "$base/out/notes-reopened.qnt"
admit notes-reopened.input "$base/out/reopened.input"
call ann POST "/apps/$app/bundles" "$base/out/reopened.bundle"
reopened_hash=$(said bundle) reopened_at=$(number position)
echo "version off a final status: ${reopened_hash:-none} at ${reopened_at:-none}"
follow "/status/$app" "${reopened_at:-0}"
echo "\$ the status after the version off a final status names $(said bundle)"
over_reopened=$(hash_file "${reopened_hash:-$tagged_hash}" "$base/out/parent-reopened")

# ---- a version over that one that changes an action: admitted, deployed and served ----
bundle_of "$base/out/rewritten.bundle" parent "$over_reopened" spec.qnt "$base/out/notes-rewritten.qnt"
bundle_of "$base/out/rewritten.input" parent "$over_reopened" parent/parent "$over_tagged" \
    parent/spec.qnt "$base/out/notes-reopened.qnt" spec.qnt "$base/out/notes-rewritten.qnt"
admit notes-rewritten.input "$base/out/rewritten.input"
call ann POST "/apps/$app/bundles" "$base/out/rewritten.bundle"
rewritten_hash=$(said bundle) rewritten_at=$(number position)
echo "version that changes an action: ${rewritten_hash:-none} at ${rewritten_at:-none}"
follow "/status/$app" "${rewritten_at:-0}"
echo "\$ the status after the version that changes an action names $(said bundle)"

# ---- two concerns in one version over a first one: admitted, deployed and served. A version is proposed over the one
# served, and the notes app's served version has moved on from the first, so this goes to an app of its own ----
call ann POST /apps "$(body '{"readable_name":"notes-split"}')"
split_app=$(said app)
[ -n "$split_app" ] || { echo "no second app"; kill -9 "$pid"; exit 1; }
prefix="t$(width "$tenant")-a$(width "$split_app")-"
admit spec.qnt "$first"
call ann POST "/apps/$split_app/bundles" "$first"
split_first_at=$(number position)
# Its maker's `owner` role, as for the first app: the first version's policy lets only an owner bring a later one.
call platform POST "/tenants/$tenant/apps/$split_app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"subject-ann\",\"role\":\"owner\"}")"
follow "/status/$split_app" "${split_first_at:-0}"
bundle_of "$base/out/split.bundle" parent "$over_first" spec.qnt "$base/out/notes-split.qnt"
bundle_of "$base/out/split.input" parent "$over_first" parent/spec.qnt "$first" spec.qnt "$base/out/notes-split.qnt"
admit notes-split.input "$base/out/split.input"
call ann POST "/apps/$split_app/bundles" "$base/out/split.bundle"
split_hash=$(said bundle) split_at=$(number position)
echo "version with two concerns: ${split_hash:-none} at ${split_at:-none}"
follow "/status/$split_app" "${split_at:-0}"
echo "\$ the status after the version with two concerns names $(said bundle)"

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf"
echo "first ${first_hash:-none} second ${second_hash:-none}"
