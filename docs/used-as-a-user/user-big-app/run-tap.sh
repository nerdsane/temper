#!/bin/bash
# The node with a tap between it and its bucket: run-tap.sh <run directory> <s3 port> <node port> <tap port> <spec>
base=$1; s3port=$2; port=$3; tapport=$4; spec=$5
. "$(dirname "$0")/lib.sh"
start_bucket user-big-app-s3-$s3port "$s3port"
python3 -I "$(dirname "$0")/tap.py" "$tapport" "$s3port" "$base/out/tap" &
tappid=$!
endpoint=http://127.0.0.1:$tapport
make_people
read -r sx sy <"$base/keys/site.pub"
trap 'stop_node; kill $tappid 2>/dev/null; docker rm -f $bucket_name >/dev/null 2>&1' EXIT
start_node || exit 1
call platform POST /tenants '{}'
tenant=$(said tenant)
call platform POST "/tenants/$tenant/issuers" "{\"issuer\":\"$site\",\"audience\":\"shop\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}"
call owner POST /apps '{"readable_name":"spoke and chain"}'
app=$(said app)
prefix="t$(width "$tenant")-a$(width "$app")-"
store=$base/stores/$prefix
PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$store" >"$base/out/admission"
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || exit 1
stop_node
start_node --app "$prefix" "$hash" "$store/$hash" || exit 1
callf owner POST "/apps/$app/bundles" "$spec"
A=/apps/$app/tdata
call owner POST "$A/Mechanic('m0')/App.hire" '{"name":"M"}'
for i in $(seq 1 25); do
  t=$(now); code=$(curl -sS --config "$base/keys/curl.conf" -o /dev/null -w '%{http_code}' -X POST -H "Idempotency-Key: m$i" --data-binary '{"name":"M"}' "http://127.0.0.1:$port$A/Mechanic('m$i')/App.hire"); echo "$(now) hire m$i $code $(took "$t")"
done | tee "$base/out/moves" | awk '{print $NF}' | tr '\n' ' '; echo
