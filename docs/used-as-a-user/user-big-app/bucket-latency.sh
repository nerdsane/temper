#!/bin/bash
# How long the bucket itself takes, with nothing of Temper's in the way: PUTs with If-None-Match and GETs by curl, one connection each.
base=$1; port=$2
. "$(dirname "$0")/lib.sh"
start_bucket user-big-app-s3-$port "$port"
trap 'docker rm -f $bucket_name >/dev/null 2>&1' EXIT
echo hello >"$base/out/obj"
for i in $(seq 1 120); do
  t=$(now); code=$(curl -s --config "$base/keys/s3curl.conf" -o /dev/null -w '%{http_code}' -H 'If-None-Match: *' -T "$base/out/obj" "$endpoint/run/x$i"); printf '%s:%s ' "$code" "$(took "$t")"
done; echo
for i in $(seq 1 60); do
  t=$(now); code=$(curl -s --config "$base/keys/s3curl.conf" -o /dev/null -w '%{http_code}' "$endpoint/run/x$i"); printf '%s:%s ' "$code" "$(took "$t")"
done; echo
uptime
