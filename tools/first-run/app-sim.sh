#!/bin/bash
# One app's moves on a running node, for checks/44-app-sim to hold the app runner to:
#   tools/first-run/app-sim.sh <run directory> <bucket endpoint> <bucket name> <file of the bucket's keys> <bundle> <request>
# From a checkout with temper-serve and temper-admission built, as tools/first-run/run.sh says. The request is what
# temper-sim-app takes (docs/app-sim/README.md): its grants are given through the node's grant routes, then each move is
# sent as the principal it names, in its order, and once the node has settled every record a move names is read back,
# as the principal of the first move that names it.
# A principal with a `client_id` is an agent acting for its subject, signed in under a binding of its issuer (the site's,
# or the one its `issuer` names) that signs no people in and lists every `agent_kind` the request names for it. Its person
# is that issuer's subject, so an agent under an issuer of its own acts for a person no grant names.
# <run directory>/out/answers.jsonl holds each move's answer, `{"code":<http status>,"said":<body>}`, and
# out/records.jsonl each record as `{"record":"<Type>('<id>')","code":<http status>,"said":<body>}`. A bundle with a
# `.stand-in` file beside it is admitted with that list of module hashes as the operator's stand-in passes (decision 143
# (10)). Every key is made here, for this run, and nothing prints one.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
base=$1 endpoint=$2 bucket=$3 bucket_keys=$4 bundle=$5 request=$6
built=${CARGO_TARGET_DIR:-$root/target}/debug
tools=$HOME/opt/solvers:$(dirname "$(rustup which rustc)"):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$built:${MODULE_COMPILE_DIR:-$built}:$PATH
token="python3 -I $root/tools/first-run/token.py"
port=${FIRST_RUN_PORT:-18090}
url=http://127.0.0.1:$port
mkdir -p "$base/keys" "$base/data" "$base/out" "$base/stores"
ulimit -n "$(ulimit -Hn)"
keys=$base/keys
chmod 700 "$keys"
pid=
# The request's fields, read once: who the moves run as, the grants, and the moves as lines.
python3 -I - "$request" "$base/out" <<'EOF' || exit 2
import hashlib, json, sys
request = json.load(open(sys.argv[1]))
out = sys.argv[2]
# Who calls: a name for each principal's token, then its subject, client id, agent kind and issuer, "-" for none (the
# site's). An issuer is named in the token's name by a digest, since it is a URL.
def caller(principal):
    client, kind, issuer = (principal.get(k, "-") for k in ("client_id", "agent_kind", "issuer"))
    name = principal["subject"] if client == "-" else "+".join((principal["subject"], client, kind))
    if issuer != "-":
        name += "@" + hashlib.sha256(issuer.encode()).hexdigest()[:12]
    return name, (name, principal["subject"], client, kind, issuer)
people = {caller({"subject": "subject-ann"})[1]}
for grant in request.get("grants", []):
    people.add(caller({"subject": grant["subject"]})[1])
for move in request["moves"]:
    people.add(caller(move["principal"])[1])
open(out + "/people", "w").write("".join(" ".join(p) + "\n" for p in sorted(people)))
# Each issuer's bindings beyond the site's for people: one that signs people in for an issuer of its own a person calls
# under, and one for the agents an issuer signs, signing no people in and listing every kind they name.
bindings = set()
for _, _, client, _, issuer in people:
    if client == "-" and issuer != "-":
        bindings.add((issuer, "records", '"signs_people_in":true'))
for issuer in sorted({p[4] for p in people if p[2] != "-"}):
    kinds = sorted({p[3] for p in people if p[2] != "-" and p[4] == issuer and p[3] != "-"})
    bindings.add((issuer, "agents", '"signs_people_in":false' + (',"agent_kinds":' + json.dumps(kinds) if kinds else "")))
open(out + "/bindings", "w").write("".join("%s %s %s\n" % b for b in sorted(bindings)))
with open(out + "/grants", "w") as f:
    for grant in request.get("grants", []):
        f.write("%s %s\n" % (grant["subject"], grant["role"]))
with open(out + "/moves", "w") as f:
    for i, move in enumerate(request["moves"], 1):
        f.write("%s %s %s\n" % (caller(move["principal"])[0], move["record"], move["action"]))
        open(out + "/body-%d" % i, "w").write(json.dumps(move["input"]))
# Each record a move names, read back as whoever first moved it, since an app's policy may let no one else read it, and
# where the app refuses that caller a read (a stranger whose move was refused), as each other caller in turn.
callers = list(dict.fromkeys(caller(move["principal"])[0] for move in request["moves"]))
records = {}
for move in request["moves"]:
    records.setdefault(move["record"], caller(move["principal"])[0])
open(out + "/records", "w").write("".join(
    "%s %s\n" % (",".join([who] + [c for c in callers if c != who]), r) for r, who in records.items()))
EOF

# ---- what is made for this run ----
umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
operator=https://operator.first-run.invalid/ site=https://site.first-run.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
while read -r who subject client kind issuer; do
    [ "$issuer" = - ] && issuer=$site
    if [ "$client" = - ]; then
        $token sign "$keys/site.pem" k1 "$issuer" records "$subject" >"$keys/$who.token"
    else
        $token sign "$keys/site.pem" k1 "$issuer" agents "$subject" "$client" ${kind#-} >"$keys/$who.token"
    fi
done <"$base/out/people"
"$root/tools/first-run/node-keys.sh" "$keys"
umask 022

# ---- the node, as its own process ----
serving=()
start_node() {
    "$built/temper-serve" --listen ":$port" --bucket-endpoint "$endpoint" --bucket "$bucket" \
        --bucket-keys "$bucket_keys" --node 1 --data "$base/data" --root-key "$keys/root" \
        --platform-issuer "$keys/operator-issuer" --messaging ":$((port + 1))" --node-authority "$keys/node-authority.pem" \
        --node-certificate "$keys/node.pem" --node-key "$keys/node-key.pem" --stores "$base/stores" "${serving[@]}" \
        >>"$base/out/node.log" 2>&1 &
    pid=$!
    echo "\$ temper-serve --listen :$port --bucket $bucket ${serving[*]}  # pid $pid"
}
wait_for_life() {
    for _ in $(seq 1 900); do
        [ "$(grep -c 'listening on' "$base/out/node.log")" -ge "$1" ] && return 0
        kill -0 "$pid" 2>/dev/null || { echo "the node exited"; tail -n 20 "$base/out/node.log"; exit 2; }
        sleep 0.2
    done
    echo "the node did not come up"; exit 2
}
n=0
call() { # <who> <method> <path> [file holding the body]
    local who=$1 method=$2 path=$3 body=${4:-} conf="$keys/curl.conf" args=()
    n=$((n + 1))
    printf 'header = "Authorization: Bearer %s"\n' "$(cat "$keys/$who.token")" >"$conf"
    if [ "$method" = POST ]; then
        args=(-X POST -H "Idempotency-Key: app-sim-$n" --data-binary "@${body:-/dev/null}")
    fi
    code=$(curl -sS --max-time 120 --config "$conf" -o "$base/out/said" -w '%{http_code}' "${args[@]}" "$url$path")
    echo "\$ curl -X $method $url$path  # as $who"
    echo "$code $(cut -c1-300 "$base/out/said")"
}
said() { sed -n "s/.*\"$1\":\"\\([^\"]*\\)\".*/\\1/p" "$base/out/said"; }
body() { printf '%s' "$1" >"$base/out/body"; echo "$base/out/body"; }
# The answer just heard, as one line of JSON.
answer_line() { python3 -I -c 'import json,sys; s=open(sys.argv[2]).read()
try: said=json.loads(s)
except ValueError: said=s
print(json.dumps({**({"record":sys.argv[3]} if len(sys.argv)>3 else {}),"code":int(sys.argv[1]),"said":said},sort_keys=True))' "$code" "$base/out/said" "$@"; }

# ---- a tenant, an issuer and an app ----
start_node
wait_for_life 1
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
[ -n "$tenant" ] || { echo "no tenant: this needs a bucket no earlier run used"; kill -9 "$pid"; exit 2; }
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"records\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
while read -r issuer audience marks; do
    [ "$issuer" = - ] && issuer=$site
    call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$issuer\",\"audience\":\"$audience\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],$marks}")"
    [ "${code:0:1}" = 2 ] || { echo "the binding of $issuer for $audience was refused"; kill -9 "$pid"; exit 2; }
done <"$base/out/bindings"
call subject-ann POST /apps "$(body '{"readable_name":"app-sim"}')"
app=$(said app)
[ -n "$app" ] || { echo "no app"; kill -9 "$pid"; exit 2; }
width() { printf '%32s' "$1" | tr ' ' 0; }
prefix="t$(width "$tenant")-a$(width "$app")-"

# ---- admission, a program of its own, writing to the app's own store ----
store=$base/stores/$prefix
stand_in=()
[ -f "${bundle%.*}.stand-in" ] && stand_in=(--stand-in-passes "${bundle%.*}.stand-in")
echo "\$ temper-admission --bundle $bundle --store $store ${stand_in[*]}"
PATH=$tools "$built/temper-admission" --bundle "$bundle" --store "$store" "${stand_in[@]}" >"$base/out/admission"
grep -v '^bound ' "$base/out/admission" | tail -n 3
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || { kill -9 "$pid"; exit 2; }
echo "$hash" >"$base/out/hash"
echo "$store/$hash" >"$base/out/verdicts"

echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
serving=(--app "$prefix" "$hash" "$store/$hash")
start_node
wait_for_life 2

# ---- the request's grants: the first through the platform's route, the rest by that owner ----
first=
while read -r subject role; do
    if [ -z "$first" ]; then
        call platform POST "/tenants/$tenant/apps/$app/grants" "$(body "{\"issuer\":\"$site\",\"subject\":\"$subject\",\"role\":\"$role\"}")"
        first=$subject
    else
        call "$first" POST "/apps/$app/grants" "$(body "{\"subject\":\"$subject\",\"role\":\"$role\"}")"
    fi
done <"$base/out/grants"
call "${first:-subject-ann}" POST "/apps/$app/bundles" "$bundle"
# A grant reaches the authorizer when the node next asks for the app's grants.
sleep 11

# ---- each move, in its order ----
: >"$base/out/answers.jsonl"
i=0
while read -r subject record action; do
    i=$((i + 1))
    call "$subject" POST "/apps/$app/tdata/$record/App.$action" "$base/out/body-$i"
    answer_line >>"$base/out/answers.jsonl"
done <"$base/out/moves"

# ---- settled: what every record holds, read until two reads a few seconds apart agree, past the request's last timer ----
settle=${APP_SIM_SETTLE_SECONDS:-25}
sleep "$settle"
read_all() {
    : >"$1"
    while read -r whom record; do
        for who in ${whom//,/ }; do
            call "$who" GET "/apps/$app/tdata/$record" >/dev/null
            [ "$code" = 403 ] || break
        done
        answer_line "$record" >>"$1"
    done <"$base/out/records"
}
read_all "$base/out/records.jsonl"
for _ in $(seq 1 20); do
    sleep 3
    read_all "$base/out/records-again.jsonl"
    cmp -s "$base/out/records.jsonl" "$base/out/records-again.jsonl" && break
    mv "$base/out/records-again.jsonl" "$base/out/records.jsonl"
done
echo "\$ kill -9 $pid"; kill -9 "$pid"; wait "$pid" 2>/dev/null
rm -f "$keys/curl.conf"
