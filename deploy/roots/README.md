# The roots a node trusts by default

`mozilla.pem` is the file a node's app destinations (and its vault store) trust when its operator names no
`EGRESS_AUTHORITIES_FILE`: `deploy/user/node.sh` sends it to every user node, and `deploy/init-node.sh` gives it to a
node whose keys directory holds no authorities yet. temper-serve trusts exactly the roots in that one file and has no
built-in set (decision 143, item 12).

- **What it is:** Mozilla's public root CA bundle as curl packages it, `cacert-2026-11-05.pem`
  ("Certificate data from Mozilla as of: Thu Nov 5 04:12:01 2026 GMT"), 118 roots, byte for byte.
- **sha256:** `427c064216761a1e72a8b30f0d954d08cb6e4435a82091fb865afd20c8497285` (`mozilla.pem.sha256`), the same as
  `https://curl.se/ca/cacert-2026-11-05.pem.sha256`.
- **Why:** Rita, 25 Nov 2026 16:46 ET: every V2 node trusts Mozilla's public roots. Nodes had trusted only the two
  roots in staging's file (Amazon Root CA 1, GTS Root R4), so destinations to Let's Encrypt hosts (Alpaca, Unusual Whales) and
  DigiCert hosts (sec.gov, FRED, Reddit) failed with status 0.

## Updating it

1. Pick the newest dated file on `https://curl.se/docs/caextract.html`, `cacert-<date>.pem`.
2. Download it and its `.sha256` from `https://curl.se/ca/`, and check one against the other (`shasum -a 256 -c`).
3. Replace `mozilla.pem` with it unchanged, put the new sum in `mozilla.pem.sha256` (`<sum>  mozilla.pem`), and the
   date, sum and count of roots here.
4. `checks/44-real-socket` then reads every block through the node's own parser (temper-egress `Authorities::from_pem`):
   a block TLS takes as no authority would leave a node that will not serve.
5. A running node takes the new file only when its keys are sent again (`node.sh`, or the file put in
   `~/node/keys/egress-authorities.pem` by hand) and temper-serve restarts.
