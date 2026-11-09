#!/bin/bash
# A node's certificate and the authority over it, for one run: tools/first-run/node-keys.sh <directory>. Nodes check the name
# temperd and not an address, since a lease's address changes (`temperd_runtime::TLS_NAME`).
set -eu
keys=$1
curve=(-newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes)
openssl req -x509 "${curve[@]}" -subj "/CN=first run's authority" -days 2 \
    -keyout "$keys/node-authority-key.pem" -out "$keys/node-authority.pem" 2>/dev/null
openssl req -new "${curve[@]}" -subj /CN=temperd -keyout "$keys/node-key.pem" -out "$keys/node.csr" 2>/dev/null
openssl x509 -req -in "$keys/node.csr" -CA "$keys/node-authority.pem" -CAkey "$keys/node-authority-key.pem" -CAcreateserial \
    -days 2 -out "$keys/node.pem" \
    -extfile <(printf 'subjectAltName=DNS:temperd\nextendedKeyUsage=serverAuth,clientAuth\nbasicConstraints=CA:FALSE\n') 2>/dev/null
rm -f "$keys/node.csr" "$keys/node-authority-key.pem" "$keys/node-authority.srl"
