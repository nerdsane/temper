// ---- Middleware building blocks, over bytes: SHA-256 (FIPS 180-4) and HMAC-SHA256 (RFC 2104), hex and base64
// (RFC 4648), a comparison that reads every byte, the values of auth headers, a secret set at a JSON path, and webhook
// signature checks in Stripe's and Slack's shapes. Verus proves each in bounds and without overflow, with the lengths
// it says; that the values are SHA-256's and HMAC's own is shown by the published test vectors. It builds on the JSON
// kit (json-calendar-v1), which a module names on the line before this one.

fn rotr(x: u32, n: u32) -> u32
    requires 0 < n < 32,
{
    (x >> n) | (x << (32 - n))
}

fn add2(a: u32, b: u32) -> u32 {
    ((a as u64 + b as u64) % 4294967296) as u32
}

// One 64-byte block of `m` at `at` into the state `h`.
fn compress(h: &Vec<u32>, m: &Vec<u8>, at: usize) -> (r: Vec<u32>)
    requires h.len() == 8, at + 64 <= m.len(),
    ensures r.len() == 8,
{
    let k: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut w: Vec<u32> = Vec::new();
    let mut t: usize = 0;
    while t < 16
        invariant w.len() == t, t <= 16, at + 64 <= m.len(),
        decreases 16 - t,
    {
        let b0 = m[at + 4 * t] as u32;
        let b1 = m[at + 4 * t + 1] as u32;
        let b2 = m[at + 4 * t + 2] as u32;
        let b3 = m[at + 4 * t + 3] as u32;
        w.push(b0 * 16777216 + b1 * 65536 + b2 * 256 + b3);
        t = t + 1;
    }
    while t < 64
        invariant w.len() == t, 16 <= t <= 64,
        decreases 64 - t,
    {
        let x = w[t - 15];
        let y = w[t - 2];
        let s0 = rotr(x, 7) ^ rotr(x, 18) ^ (x >> 3);
        let s1 = rotr(y, 17) ^ rotr(y, 19) ^ (y >> 10);
        let next = add2(add2(w[t - 16], s0), add2(w[t - 7], s1));
        w.push(next);
        t = t + 1;
    }
    let mut a = h[0];
    let mut b = h[1];
    let mut c = h[2];
    let mut d = h[3];
    let mut e = h[4];
    let mut f = h[5];
    let mut g = h[6];
    let mut hh = h[7];
    let mut i: usize = 0;
    while i < 64
        invariant w.len() == 64, i <= 64,
        decreases 64 - i,
    {
        let s1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
        let ch = (e & f) ^ ((e ^ 0xffffffff) & g);
        let t1 = add2(add2(add2(hh, s1), add2(ch, k[i])), w[i]);
        let s0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = add2(s0, maj);
        hh = g;
        g = f;
        f = e;
        e = add2(d, t1);
        d = c;
        c = b;
        b = a;
        a = add2(t1, t2);
        i = i + 1;
    }
    let mut r: Vec<u32> = Vec::new();
    r.push(add2(h[0], a));
    r.push(add2(h[1], b));
    r.push(add2(h[2], c));
    r.push(add2(h[3], d));
    r.push(add2(h[4], e));
    r.push(add2(h[5], f));
    r.push(add2(h[6], g));
    r.push(add2(h[7], hh));
    r
}

// SHA-256 of `msg`, 32 bytes.
pub fn sha256(msg: &[u8]) -> (r: Vec<u8>)
    ensures r.len() == 32,
{
    let mut m: Vec<u8> = Vec::new();
    push_all(&mut m, msg);
    m.push(128);
    let rem = m.len() % 64;
    let zeros = if rem <= 56 { 56 - rem } else { 120 - rem };
    let mut z: usize = 0;
    while z < zeros
        invariant z <= zeros,
        decreases zeros - z,
    {
        m.push(0);
        z = z + 1;
    }
    // The message's length in bits, big-endian, for any message shorter than 2^61 bytes.
    let bits: u64 = ((msg.len() as u64) % 2305843009213693952) * 8;
    let mut shift: u64 = 72057594037927936;
    let mut j: usize = 0;
    while j < 8
        invariant j <= 8, shift >= 1,
        decreases 8 - j,
    {
        m.push(((bits / shift) % 256) as u8);
        shift = if shift >= 256 { shift / 256 } else { 1 };
        j = j + 1;
    }
    let mut h: Vec<u32> = Vec::new();
    h.push(0x6a09e667);
    h.push(0xbb67ae85);
    h.push(0x3c6ef372);
    h.push(0xa54ff53a);
    h.push(0x510e527f);
    h.push(0x9b05688c);
    h.push(0x1f83d9ab);
    h.push(0x5be0cd19);
    let mut at: usize = 0;
    while at <= m.len() && m.len() - at >= 64
        invariant h.len() == 8,
        decreases m.len() - at,
    {
        h = compress(&h, &m, at);
        at = at + 64;
    }
    let mut r: Vec<u8> = Vec::new();
    let mut q: usize = 0;
    while q < 8
        invariant h.len() == 8, q <= 8, r.len() == 4 * q,
        decreases 8 - q,
    {
        let x = h[q];
        r.push(((x / 16777216) % 256) as u8);
        r.push(((x / 65536) % 256) as u8);
        r.push(((x / 256) % 256) as u8);
        r.push((x % 256) as u8);
        q = q + 1;
    }
    r
}

// HMAC-SHA256 of `msg` under `key`, 32 bytes.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> (r: Vec<u8>)
    ensures r.len() == 32,
{
    let k0: Vec<u8> = if key.len() > 64 { sha256(key) } else { copy_bytes(key) };
    let mut inner: Vec<u8> = Vec::new();
    let mut outer: Vec<u8> = Vec::new();
    let mut j: usize = 0;
    while j < 64
        invariant j <= 64,
        decreases 64 - j,
    {
        let b: u8 = if j < k0.len() { k0[j] } else { 0 };
        inner.push(b ^ 0x36);
        outer.push(b ^ 0x5c);
        j = j + 1;
    }
    push_all(&mut inner, msg);
    let first = sha256(inner.as_slice());
    push_all(&mut outer, first.as_slice());
    sha256(outer.as_slice())
}

fn hex_digit(v: u8) -> u8
    requires v < 16,
{
    if v < 10 { 48 + v } else { 87 + v }
}

// Lowercase hex, two characters a byte.
pub fn to_hex(b: &[u8]) -> (r: Vec<u8>)
    ensures r.len() == 2 * b.len(),
{
    let mut r: Vec<u8> = Vec::new();
    let n = b.len();
    let mut i: usize = 0;
    while i < n
        invariant n == b.len(), i <= n, r.len() == 2 * i,
        decreases n - i,
    {
        r.push(hex_digit(b[i] / 16));
        r.push(hex_digit(b[i] % 16));
        i = i + 1;
    }
    r
}

fn hex_value(c: u8) -> (r: Option<u8>)
    ensures r matches Some(x) ==> x < 16,
{
    if c >= 48 && c <= 57 {
        Some(c - 48)
    } else if c >= 97 && c <= 102 {
        Some(c - 87)
    } else if c >= 65 && c <= 70 {
        Some(c - 55)
    } else {
        None
    }
}

// The bytes a hex text writes, either case, or none where it is not hex of whole bytes.
pub fn from_hex(b: &[u8]) -> Option<Vec<u8>> {
    let n = b.len();
    if n % 2 != 0 {
        return None;
    }
    let mut r: Vec<u8> = Vec::new();
    let mut i: usize = 0;
    while n - i >= 2
        invariant n == b.len(), i <= n,
        decreases n - i,
    {
        let hi = match hex_value(b[i]) { Some(x) => x, None => return None };
        let lo = match hex_value(b[i + 1]) { Some(x) => x, None => return None };
        r.push(hi * 16 + lo);
        i = i + 2;
    }
    Some(r)
}

fn b64_digit(v: u8, url: bool) -> u8
    requires v < 64,
{
    if v < 26 {
        65 + v
    } else if v < 52 {
        71 + v
    } else if v < 62 {
        v - 4
    } else if v == 62 {
        if url { 45 } else { 43 }
    } else {
        if url { 95 } else { 47 }
    }
}

fn b64_encode(b: &[u8], url: bool, pad: bool) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let n = b.len();
    let mut i: usize = 0;
    while n - i >= 3
        invariant n == b.len(), i <= n,
        decreases n - i,
    {
        let x0 = b[i];
        let x1 = b[i + 1];
        let x2 = b[i + 2];
        out.push(b64_digit(x0 / 4, url));
        out.push(b64_digit((x0 % 4) * 16 + x1 / 16, url));
        out.push(b64_digit((x1 % 16) * 4 + x2 / 64, url));
        out.push(b64_digit(x2 % 64, url));
        i = i + 3;
    }
    if n - i == 1 {
        let x0 = b[i];
        out.push(b64_digit(x0 / 4, url));
        out.push(b64_digit((x0 % 4) * 16, url));
        if pad {
            out.push(61);
            out.push(61);
        }
    } else if n - i == 2 {
        let x0 = b[i];
        let x1 = b[i + 1];
        out.push(b64_digit(x0 / 4, url));
        out.push(b64_digit((x0 % 4) * 16 + x1 / 16, url));
        out.push(b64_digit((x1 % 16) * 4, url));
        if pad {
            out.push(61);
        }
    }
    out
}

// Base64 with padding (RFC 4648 section 4).
pub fn to_base64(b: &[u8]) -> Vec<u8> {
    b64_encode(b, false, true)
}

// Base64url without padding (RFC 4648 section 5), as JWTs write it.
pub fn to_base64url(b: &[u8]) -> Vec<u8> {
    b64_encode(b, true, false)
}

// Whether two byte strings are the same, reading every byte of them whatever it finds, so the time it takes says
// nothing of where they differ. Only their lengths show.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let n = a.len();
    let mut diff: u8 = 0;
    let mut k: usize = 0;
    while k < n
        invariant n == a.len(), n == b.len(), k <= n,
        decreases n - k,
    {
        diff = diff | (a[k] ^ b[k]);
        k = k + 1;
    }
    diff == 0
}

// `prefix` then `secret`: a header value such as `Bearer <secret>` or `Token <secret>`. The header's name is the
// caller's.
pub fn prefixed(prefix: &[u8], secret: &[u8]) -> Vec<u8> {
    let mut out = copy_bytes(prefix);
    push_all(&mut out, secret);
    out
}

// `Bearer <secret>`.
pub fn bearer(secret: &[u8]) -> Vec<u8> {
    prefixed(b"Bearer ", secret)
}

// `Basic <base64 of user:password>` (RFC 7617).
pub fn basic(user: &[u8], password: &[u8]) -> Vec<u8> {
    let mut pair = copy_bytes(user);
    pair.push(58);
    push_all(&mut pair, password);
    prefixed(b"Basic ", to_base64(pair.as_slice()).as_slice())
}

// Whether a byte may stand in a header's name: an RFC 9110 tchar.
fn is_tchar(c: u8) -> bool {
    (48 <= c && c <= 57) || (65 <= c && c <= 90) || (97 <= c && c <= 122) || c == 33 || c == 35 || c == 36
        || c == 37 || c == 38 || c == 39 || c == 42 || c == 43 || c == 45 || c == 46 || c == 94 || c == 95
        || c == 96 || c == 124 || c == 126
}

// Whether a byte may stand in a header's value (RFC 9110 field-value): tab, a visible byte, space or obs-text, so
// never CR, LF, NUL or another control byte that could end the header or start another.
fn is_field_byte(c: u8) -> bool {
    c == 9 || (32 <= c && c <= 126) || c >= 128
}

fn all_are(b: &[u8], name: bool) -> bool {
    let n = b.len();
    let mut i: usize = 0;
    while i < n
        invariant n == b.len(), i <= n,
        decreases n - i,
    {
        let ok = if name { is_tchar(b[i]) } else { is_field_byte(b[i]) };
        if !ok {
            return false;
        }
        i = i + 1;
    }
    true
}

// One header from a secret: its name and the prefix (empty for none) before the secret, as Railway's
// `Project-Access-Token`, a vendor's `DD-API-KEY` or `Authorization` with `Bearer `. None where the name is no
// token or the value would hold a byte a header may not.
pub fn header(name: &[u8], prefix: &[u8], secret: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let value = prefixed(prefix, secret);
    if name.len() == 0 || !all_are(name, true) || !all_are(value.as_slice(), false) {
        return None;
    }
    Some((copy_bytes(name), value))
}

// Several headers, one for each name with its prefix and secret at the same place, as a vendor's `DD-API-KEY` and
// `DD-APPLICATION-KEY` on one request. None where the lists differ in length or any one header would be refused.
pub fn headers(names: &Vec<Vec<u8>>, prefixes: &Vec<Vec<u8>>, secrets: &Vec<Vec<u8>>) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
    let n = names.len();
    if prefixes.len() != n || secrets.len() != n {
        return None;
    }
    let mut out: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut i: usize = 0;
    while i < n
        invariant n == names.len(), n == prefixes.len(), n == secrets.len(), i <= n,
        decreases n - i,
    {
        match header(names[i].as_slice(), prefixes[i].as_slice(), secrets[i].as_slice()) {
            Some(one) => out.push(one),
            None => return None,
        }
        i = i + 1;
    }
    Some(out)
}

// A dotted path's names, or none where one is empty.
fn path_names(path: &[u8]) -> (r: Option<Vec<Vec<u8>>>)
    ensures r matches Some(names) ==> names.len() >= 1,
{
    let mut names: Vec<Vec<u8>> = Vec::new();
    let mut name: Vec<u8> = Vec::new();
    let n = path.len();
    let mut i: usize = 0;
    while i < n
        invariant n == path.len(), i <= n,
        decreases n - i,
    {
        if path[i] == 46 {
            if name.len() == 0 {
                return None;
            }
            names.push(name);
            name = Vec::new();
        } else {
            name.push(path[i]);
        }
        i = i + 1;
    }
    if name.len() == 0 {
        return None;
    }
    names.push(name);
    Some(names)
}

fn set_at(members: &mut Vec<Member>, names: &Vec<Vec<u8>>, at: usize, value: J)
    requires at < names.len(),
    decreases names.len() - at,
{
    if at + 1 == names.len() {
        set_raw(members, names[at].as_slice(), value);
        return;
    }
    let key = escaped(names[at].as_slice());
    let mut inner: Vec<Member> = match find_key(members, key.as_slice()) {
        Some(i) => {
            let old = members.remove(i);
            match old.value {
                J::Obj(held) => held,
                _ => Vec::new(),
            }
        }
        None => Vec::new(),
    };
    set_at(&mut inner, names, at + 1, value);
    members.push(Member { key, value: J::Obj(inner) });
}

// The JSON object `body` with the string `secret` at the dotted `path` (`env.CODEX_API_KEY`), each object on the way
// made where it is missing and a value that is no object replaced by one; an empty body is an empty object. None where
// the body is JSON but no object, is not JSON, or the path has an empty name.
pub fn fill_json(body: &String, path: &[u8], secret: &[u8]) -> Option<String> {
    let names = match path_names(path) { Some(names) => names, None => return None };
    let mut members: Vec<Member> = if body.as_bytes().len() == 0 {
        obj()
    } else {
        match parse(body) {
            Some(J::Obj(held)) => held,
            _ => return None,
        }
    };
    set_at(&mut members, &names, 0, J::Str(escaped(secret)));
    Some(to_text(&J::Obj(members)))
}

// The bytes of `b` from `from` up to `to`.
fn copy_range(b: &[u8], from: usize, to: usize) -> (r: Vec<u8>)
    requires from <= to <= b.len(),
{
    let mut r: Vec<u8> = Vec::new();
    let mut i = from;
    while i < to
        invariant from <= i <= to, to <= b.len(),
        decreases to - i,
    {
        r.push(b[i]);
        i = i + 1;
    }
    r
}

// Whether `at` is no more than `tolerance` seconds from `now`, either side.
pub fn in_window(now: i64, at: i64, tolerance: i64) -> bool {
    let gap: i128 = if at as i128 > now as i128 { at as i128 - now as i128 } else { now as i128 - at as i128 };
    gap <= tolerance as i128
}

// Stripe's `Stripe-Signature` header (`t=<seconds>,v1=<hex>[,v1=<hex>...]`) over the raw body, under the endpoint's
// secret: one v1 is the HMAC-SHA256 in hex of `<t>.<body>`, and t is within `tolerance` seconds of `now`.
pub fn stripe_verify(header: &[u8], body: &[u8], secret: &[u8], now: i64, tolerance: i64) -> bool {
    let mut t_text: Vec<u8> = Vec::new();
    let mut signatures: Vec<Vec<u8>> = Vec::new();
    let n = header.len();
    let mut i: usize = 0;
    while i < n
        invariant n == header.len(), i <= n,
        decreases n - i,
    {
        let mut end = i;
        while end < n && header[end] != 44
            invariant n == header.len(), i <= end <= n,
            decreases n - end,
        {
            end = end + 1;
        }
        if end - i >= 2 && header[i] == 116 && header[i + 1] == 61 {
            t_text = copy_range(header, i + 2, end);
        }
        if end - i >= 3 && header[i] == 118 && header[i + 1] == 49 && header[i + 2] == 61 {
            signatures.push(copy_range(header, i + 3, end));
        }
        i = if end < n { end + 1 } else { n };
    }
    let t = match int_of(t_text.as_slice()) { Some(t) => t, None => return false };
    if !in_window(now, t, tolerance) {
        return false;
    }
    let mut signed = copy_bytes(t_text.as_slice());
    signed.push(46);
    push_all(&mut signed, body);
    let expected = to_hex(hmac_sha256(secret, signed.as_slice()).as_slice());
    let mut found = false;
    let count = signatures.len();
    let mut k: usize = 0;
    while k < count
        invariant count == signatures.len(), k <= count,
        decreases count - k,
    {
        if ct_eq(signatures[k].as_slice(), expected.as_slice()) {
            found = true;
        }
        k = k + 1;
    }
    found
}

// Slack's `X-Slack-Signature` (`v0=<hex>`) over `v0:<timestamp>:<body>`, under the app's signing secret, with
// `X-Slack-Request-Timestamp` within `tolerance` seconds of `now`.
pub fn slack_verify(timestamp: &[u8], signature: &[u8], body: &[u8], secret: &[u8], now: i64, tolerance: i64) -> bool {
    let t = match int_of(timestamp) { Some(t) => t, None => return false };
    if !in_window(now, t, tolerance) {
        return false;
    }
    let mut base: Vec<u8> = copy_bytes(b"v0:");
    push_all(&mut base, timestamp);
    base.push(58);
    push_all(&mut base, body);
    let expected = prefixed(b"v0=", to_hex(hmac_sha256(secret, base.as_slice()).as_slice()).as_slice());
    ct_eq(signature, expected.as_slice())
}
