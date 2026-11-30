#!/bin/bash
# The first drive: the shop with no rules, admitted, deployed and driven as its owner, a mechanic, an agent and no one.
# usage: run1.sh <run directory> <s3 port> <node port> <bundle file>
base=$1; s3port=$2; port=$3; spec=$4
. "$(dirname "$0")/lib.sh"
start_bucket user-big-app-s3-$s3port "$s3port"
make_people
read -r sx sy <"$base/keys/site.pub"
trap 'stop_node; docker rm -f $bucket_name >/dev/null 2>&1' EXIT
start_node || exit 1
call platform POST /tenants '{}'
tenant=$(said tenant)
call platform POST "/tenants/$tenant/issuers" "{\"issuer\":\"$site\",\"audience\":\"shop\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}"
call owner POST /apps '{"readable_name":"spoke and chain"}'
app=$(said app)
prefix="t$(width "$tenant")-a$(width "$app")-"
store=$base/stores/$prefix
t=$(now)
PATH=$tools "$built/temper-admission" --bundle "$spec" --store "$store" | tee "$base/out/admission" | cut -c1-300 | tee -a "$log"
note "admission took $(took "$t")s"
hash=$(sed -n 's/^admission: admitted \([0-9a-f]*\):.*/\1/p' "$base/out/admission")
[ -n "$hash" ] || exit 1
stop_node
serving=(--app "$prefix" "$hash" "$store/$hash")
start_node "${serving[@]}" || exit 1
callf owner POST "/apps/$app/bundles" "$spec"
A=/apps/$app/tdata
here=$(cd "$(dirname "$0")" && pwd)
python3 -I "$here/gateway.py" 18099 "$base/out/gateway" &
gateway=$!
trap 'stop_node; kill $gateway 2>/dev/null; docker rm -f $bucket_name >/dev/null 2>&1' EXIT
. "$5"
