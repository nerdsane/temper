#!/bin/bash
# Bucket in docker the way docs/FIRST-RUN.md says, on a port of this run's. No key prints.
# up.sh <run dir> <bucket container name> <bucket port>
set -u
run=$1 name=$2 port=$3
image=docker.io/chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0
mkdir -p "$run/s3data" "$run/secrets" "$run/keys" "$run/data" "$run/out" "$run/stores"
chmod 700 "$run/secrets" "$run/keys"
(umask 077
  { openssl rand -hex 12; openssl rand -hex 24; } >"$run/secrets/keys"
  { read -r access; read -r secret; } <"$run/secrets/keys"
  printf '{"identities":[{"name":"run","credentials":[{"accessKey":"%s","secretKey":"%s"}],"actions":["Admin","Read","Write","List"]}]}' "$access" "$secret" >"$run/secrets/s3.json"
  printf 'user = "%s:%s"\naws-sigv4 = "aws:amz:us-east-1:s3"\n' "$access" "$secret" >"$run/secrets/curl.conf"
)
chmod a+r "$run/secrets/s3.json"; chmod a+x "$run/secrets"
docker rm -f "$name" >/dev/null 2>&1
docker run -d --name "$name" --user "$(id -u):$(id -g)" -p "127.0.0.1:$port:8333" -v "$run/s3data:/data" -v "$run/secrets/s3.json:/s3.json:ro" "$image" \
  server -dir=/data -s3 -s3.config=/s3.json -s3.port=8333 -volume.max=200 -master.volumeSizeLimitMB=128 >/dev/null || exit 2
echo ready >"$run/out/ready"
for i in $(seq 1 120); do
  curl -s --config "$run/secrets/curl.conf" -o /dev/null -X PUT "http://127.0.0.1:$port/run"
  c=$(curl -s --config "$run/secrets/curl.conf" -o /dev/null -w '%{http_code}' -T "$run/out/ready" "http://127.0.0.1:$port/run/ready")
  [ "$c" = 200 ] && { curl -s --config "$run/secrets/curl.conf" -o /dev/null -X DELETE "http://127.0.0.1:$port/run/ready"; echo "bucket up after ${i}s tries"; exit 0; }
  sleep 1
done
echo "bucket never came up"; exit 2
