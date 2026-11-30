#!/usr/bin/env python3
"""What an issuer outside v2 does: a throwaway P-256 key, and credentials it signs. Standard library and openssl only.

  token.py key <pem>                      writes a new key, and prints its x and y in hex
  token.py sign <pem> <kid> <iss> <aud> <sub> [client_id [agent_kind]]    prints a credential good for an hour
"""
import base64, json, subprocess, sys, time


def b64(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def openssl(*args, data=None):
    return subprocess.run(["openssl", *args], input=data, stdout=subprocess.PIPE, check=True).stdout


def der_integers(der):
    """r and s out of an ECDSA signature's DER, each 32 bytes."""
    at = 2 + (der[1] & 0x7F if der[1] & 0x80 else 0)
    out = []
    for _ in range(2):
        length = der[at + 1]
        value = der[at + 2 : at + 2 + length].lstrip(b"\x00")
        out.append(value.rjust(32, b"\x00"))
        at += 2 + length
    return out[0] + out[1]


def main(mode, *args):
    if mode == "key":
        pem = args[0]
        openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", pem)
        point = openssl("ec", "-in", pem, "-pubout", "-outform", "DER")[-64:]
        print(point[:32].hex(), point[32:].hex())
        return
    pem, kid, iss, aud, sub, *client = args
    claims = {"iss": iss, "aud": aud, "sub": sub, "exp": int(time.time()) + 3600}
    if client:
        claims["client_id"] = client[0]
    if client[1:]:
        claims["agent_kind"] = client[1]
    head = {"alg": "ES256", "kid": kid}
    signing = f"{b64(json.dumps(head).encode())}.{b64(json.dumps(claims).encode())}"
    signature = der_integers(openssl("dgst", "-sha256", "-sign", pem, data=signing.encode()))
    print(f"{signing}.{b64(signature)}")


main(*sys.argv[1:])
