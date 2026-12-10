// HMAC verifying middleware (S-DOOR-05, S-DOOR-10): supports HMAC-SHA256 and HMAC-SHA1 hex
// signatures over either the raw body or `<signed_time>.<body>` (returning VerifiedAt(ts * 1000)).

fn ascii_lower(b: u8) -> (out: u8) {
    if b >= b'A' && b <= b'Z' {
        b + 32
    } else {
        b
    }
}

fn eq_ascii_ci(a: &Vec<u8>, b: &Vec<u8>) -> (same: bool) {
    if a.len() != b.len() {
        return false;
    }
    let mut i: usize = 0;
    while i < a.len()
        invariant
            i <= a.len(),
            a.len() == b.len(),
        decreases a.len() - i,
    {
        if ascii_lower(a[i]) != ascii_lower(b[i]) {
            return false;
        }
        i = i + 1;
    }
    true
}

fn ct_eq(a: &Vec<u8>, b: &Vec<u8>) -> (same: bool) {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    let mut i: usize = 0;
    while i < a.len()
        invariant
            i <= a.len(),
            a.len() == b.len(),
        decreases a.len() - i,
    {
        diff = diff | (a[i] ^ b[i]);
        i = i + 1;
    }
    diff == 0
}

fn add2(a: u32, b: u32) -> (out: u32) {
    (((a as u64) + (b as u64)) & 0xffff_ffffu64) as u32
}

fn rotr(x: u32, n: u32) -> (out: u32)
    requires
        0 < n && n < 32,
{
    (x >> n) | (x << (32u32 - n))
}

fn rotl(x: u32, n: u32) -> (out: u32)
    requires
        0 < n && n < 32,
{
    (x << n) | (x >> (32u32 - n))
}

fn be_u32(data: &Vec<u8>, at: usize) -> (out: u32)
    requires
        at + 4 <= data.len(),
{
    ((data[at] as u32) << 24)
        | ((data[at + 1] as u32) << 16)
        | ((data[at + 2] as u32) << 8)
        | (data[at + 3] as u32)
}

fn push_be_u32(out: &mut Vec<u8>, v: u32)
    ensures
        final(out).len() == old(out).len() + 4,
{
    out.push(((v >> 24) & 0xffu32) as u8);
    out.push(((v >> 16) & 0xffu32) as u8);
    out.push(((v >> 8) & 0xffu32) as u8);
    out.push((v & 0xffu32) as u8);
}

fn pad_md(msg: &Vec<u8>) -> (out: Vec<u8>)
    requires
        msg.len() <= 0x1fff_ffffusize,
    ensures
        out.len() % 64 == 0,
        out.len() <= 0x2000_0080usize,
{
    let mut padded: Vec<u8> = Vec::new();
    let mut i: usize = 0;
    while i < msg.len()
        invariant
            i <= msg.len(),
            padded.len() == i,
            msg.len() <= 0x1fff_ffffusize,
        decreases msg.len() - i,
    {
        padded.push(msg[i]);
        i = i + 1;
    }
    padded.push(0x80u8);
    let rem = padded.len() % 64;
    let zeros: usize = if rem <= 56 { 56 - rem } else { 120 - rem };
    let mut z: usize = 0;
    while z < zeros
        invariant
            z <= zeros,
            zeros < 64,
            padded.len() == msg.len() + 1 + z,
            msg.len() <= 0x1fff_ffffusize,
        decreases zeros - z,
    {
        padded.push(0u8);
        z = z + 1;
    }
    let bit_len: u64 = (msg.len() as u64) * 8u64;
    let hi: u32 = ((bit_len >> 32) & 0xffff_ffffu64) as u32;
    let lo: u32 = (bit_len & 0xffff_ffffu64) as u32;
    push_be_u32(&mut padded, hi);
    push_be_u32(&mut padded, lo);
    padded
}

fn sha256_k(t: usize) -> (out: u32)
    requires
        t < 64,
{
    let table: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    table[t]
}

fn sha256(msg: &Vec<u8>) -> (out: Vec<u8>)
    requires
        msg.len() <= 0x1fff_ffffusize,
    ensures
        out.len() == 32,
{
    let padded = pad_md(msg);
    let mut h0: u32 = 0x6a09e667;
    let mut h1: u32 = 0xbb67ae85;
    let mut h2: u32 = 0x3c6ef372;
    let mut h3: u32 = 0xa54ff53a;
    let mut h4: u32 = 0x510e527f;
    let mut h5: u32 = 0x9b05688c;
    let mut h6: u32 = 0x1f83d9ab;
    let mut h7: u32 = 0x5be0cd19;
    let blocks = padded.len() / 64;
    let mut b: usize = 0;
    while b < blocks
        invariant
            b <= blocks,
            padded.len() == blocks * 64,
            padded.len() <= 0x2000_0080usize,
        decreases blocks - b,
    {
        let base = b * 64;
        let mut w: Vec<u32> = Vec::new();
        let mut t: usize = 0;
        while t < 16
            invariant
                t <= 16,
                w.len() == t,
                base + 64 <= padded.len(),
            decreases 16 - t,
        {
            w.push(be_u32(&padded, base + t * 4));
            t = t + 1;
        }
        while t < 64
            invariant
                16 <= t && t <= 64,
                w.len() == t,
            decreases 64 - t,
        {
            let w15 = w[t - 15];
            let w2 = w[t - 2];
            let s0 = rotr(w15, 7) ^ rotr(w15, 18) ^ (w15 >> 3);
            let s1 = rotr(w2, 17) ^ rotr(w2, 19) ^ (w2 >> 10);
            let next = add2(add2(w[t - 16], s0), add2(w[t - 7], s1));
            w.push(next);
            t = t + 1;
        }
        let mut a = h0;
        let mut bb = h1;
        let mut c = h2;
        let mut d = h3;
        let mut e = h4;
        let mut f = h5;
        let mut g = h6;
        let mut h = h7;
        let mut r: usize = 0;
        while r < 64
            invariant
                r <= 64,
                w.len() == 64,
            decreases 64 - r,
        {
            let s1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = add2(add2(add2(h, s1), ch), add2(sha256_k(r), w[r]));
            let s0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
            let maj = (a & bb) ^ (a & c) ^ (bb & c);
            let t2 = add2(s0, maj);
            h = g;
            g = f;
            f = e;
            e = add2(d, t1);
            d = c;
            c = bb;
            bb = a;
            a = add2(t1, t2);
            r = r + 1;
        }
        h0 = add2(h0, a);
        h1 = add2(h1, bb);
        h2 = add2(h2, c);
        h3 = add2(h3, d);
        h4 = add2(h4, e);
        h5 = add2(h5, f);
        h6 = add2(h6, g);
        h7 = add2(h7, h);
        b = b + 1;
    }
    let mut digest: Vec<u8> = Vec::new();
    push_be_u32(&mut digest, h0);
    push_be_u32(&mut digest, h1);
    push_be_u32(&mut digest, h2);
    push_be_u32(&mut digest, h3);
    push_be_u32(&mut digest, h4);
    push_be_u32(&mut digest, h5);
    push_be_u32(&mut digest, h6);
    push_be_u32(&mut digest, h7);
    digest
}

fn sha1(msg: &Vec<u8>) -> (out: Vec<u8>)
    requires
        msg.len() <= 0x1fff_ffffusize,
    ensures
        out.len() == 20,
{
    let padded = pad_md(msg);
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xefcdab89;
    let mut h2: u32 = 0x98badcfe;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xc3d2e1f0;
    let blocks = padded.len() / 64;
    let mut b: usize = 0;
    while b < blocks
        invariant
            b <= blocks,
            padded.len() == blocks * 64,
            padded.len() <= 0x2000_0080usize,
        decreases blocks - b,
    {
        let base = b * 64;
        let mut w: Vec<u32> = Vec::new();
        let mut t: usize = 0;
        while t < 16
            invariant
                t <= 16,
                w.len() == t,
                base + 64 <= padded.len(),
            decreases 16 - t,
        {
            w.push(be_u32(&padded, base + t * 4));
            t = t + 1;
        }
        while t < 80
            invariant
                16 <= t && t <= 80,
                w.len() == t,
            decreases 80 - t,
        {
            let next = rotl(w[t - 3] ^ w[t - 8] ^ w[t - 14] ^ w[t - 16], 1);
            w.push(next);
            t = t + 1;
        }
        let mut a = h0;
        let mut bb = h1;
        let mut c = h2;
        let mut d = h3;
        let mut e = h4;
        let mut r: usize = 0;
        while r < 80
            invariant
                r <= 80,
                w.len() == 80,
            decreases 80 - r,
        {
            let (f, k): (u32, u32) = if r < 20 {
                ((bb & c) | ((!bb) & d), 0x5a827999)
            } else if r < 40 {
                (bb ^ c ^ d, 0x6ed9eba1)
            } else if r < 60 {
                ((bb & c) | (bb & d) | (c & d), 0x8f1bbcdc)
            } else {
                (bb ^ c ^ d, 0xca62c1d6)
            };
            let temp = add2(add2(add2(rotl(a, 5), f), e), add2(k, w[r]));
            e = d;
            d = c;
            c = rotl(bb, 30);
            bb = a;
            a = temp;
            r = r + 1;
        }
        h0 = add2(h0, a);
        h1 = add2(h1, bb);
        h2 = add2(h2, c);
        h3 = add2(h3, d);
        h4 = add2(h4, e);
        b = b + 1;
    }
    let mut digest: Vec<u8> = Vec::new();
    push_be_u32(&mut digest, h0);
    push_be_u32(&mut digest, h1);
    push_be_u32(&mut digest, h2);
    push_be_u32(&mut digest, h3);
    push_be_u32(&mut digest, h4);
    digest
}

fn hmac(use_sha1: bool, key: &Vec<u8>, msg: &Vec<u8>) -> (out: Option<Vec<u8>>) {
    if key.len() > 0x1fff_ffffusize || msg.len() > 0x1fff_ff00usize {
        return None;
    }
    let mut block_key: Vec<u8> = Vec::new();
    if key.len() > 64 {
        let hashed = if use_sha1 { sha1(key) } else { sha256(key) };
        let mut i: usize = 0;
        while i < hashed.len()
            invariant
                i <= hashed.len(),
                hashed.len() <= 32,
                block_key.len() == i,
            decreases hashed.len() - i,
        {
            block_key.push(hashed[i]);
            i = i + 1;
        }
    } else {
        let mut i: usize = 0;
        while i < key.len()
            invariant
                i <= key.len(),
                key.len() <= 64,
                block_key.len() == i,
            decreases key.len() - i,
        {
            block_key.push(key[i]);
            i = i + 1;
        }
    }
    while block_key.len() < 64
        invariant
            block_key.len() <= 64,
        decreases 64 - block_key.len(),
    {
        block_key.push(0u8);
    }
    let mut inner_in: Vec<u8> = Vec::new();
    let mut i: usize = 0;
    while i < 64
        invariant
            i <= 64,
            block_key.len() == 64,
            inner_in.len() == i,
        decreases 64 - i,
    {
        inner_in.push(block_key[i] ^ 0x36u8);
        i = i + 1;
    }
    let mut j: usize = 0;
    while j < msg.len()
        invariant
            j <= msg.len(),
            msg.len() <= 0x1fff_ff00usize,
            inner_in.len() == 64 + j,
        decreases msg.len() - j,
    {
        inner_in.push(msg[j]);
        j = j + 1;
    }
    let inner_hash = if use_sha1 { sha1(&inner_in) } else { sha256(&inner_in) };
    let mut outer_in: Vec<u8> = Vec::new();
    let mut k: usize = 0;
    while k < 64
        invariant
            k <= 64,
            block_key.len() == 64,
            outer_in.len() == k,
        decreases 64 - k,
    {
        outer_in.push(block_key[k] ^ 0x5cu8);
        k = k + 1;
    }
    let mut m: usize = 0;
    while m < inner_hash.len()
        invariant
            m <= inner_hash.len(),
            inner_hash.len() <= 32,
            outer_in.len() == 64 + m,
        decreases inner_hash.len() - m,
    {
        outer_in.push(inner_hash[m]);
        m = m + 1;
    }
    Some(if use_sha1 { sha1(&outer_in) } else { sha256(&outer_in) })
}

fn hex_digit(n: u8) -> (digit: u8)
    requires
        n < 16,
{
    if n < 10 {
        b'0' + n
    } else {
        b'a' + (n - 10)
    }
}

fn hex_encode(bytes: &Vec<u8>) -> (out: Vec<u8>) {
    let mut hex: Vec<u8> = Vec::new();
    let mut i: usize = 0;
    while i < bytes.len()
        invariant
            i <= bytes.len(),
        decreases bytes.len() - i,
    {
        hex.push(hex_digit(bytes[i] / 16));
        hex.push(hex_digit(bytes[i] % 16));
        i = i + 1;
    }
    hex
}

fn parse_u64_ascii(bytes: &Vec<u8>) -> (out: Option<i64>)
    ensures
        match out {
            Some(v) => 0 <= v && v <= 999_999_999_999_999i64,
            None => true,
        },
{
    if bytes.len() == 0 || bytes.len() > 15 {
        return None;
    }
    let mut val: i64 = 0;
    let mut i: usize = 0;
    while i < bytes.len()
        invariant
            i <= bytes.len(),
            bytes.len() <= 15,
            val >= 0,
            val <= 999_999_999_999_999i64,
        decreases bytes.len() - i,
    {
        let b = bytes[i];
        if b < b'0' || b > b'9' {
            return None;
        }
        if val > 99_999_999_999_999i64 {
            return None;
        }
        val = val * 10 + ((b - b'0') as i64);
        i = i + 1;
    }
    Some(val)
}

fn find_unique_header(headers: &Vec<Input_request_headers_item>, target: &Vec<u8>) -> (out: Option<Vec<u8>>) {
    let mut found: Option<Vec<u8>> = None;
    let mut i: usize = 0;
    while i < headers.len()
        invariant
            i <= headers.len(),
        decreases headers.len() - i,
    {
        let name = headers[i].name.clone().into_bytes();
        if eq_ascii_ci(&name, target) {
            if found.is_some() {
                return None;
            }
            found = Some(headers[i].value.clone().into_bytes());
        }
        i = i + 1;
    }
    found
}

pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { request, params, secrets, now: _ } = input;
    let mut sig_header: Option<Vec<u8>> = None;
    let mut prefix: Vec<u8> = Vec::new();
    let mut use_sha1 = false;
    let mut digest_set = false;
    let mut time_header: Option<Vec<u8>> = None;
    let mut at: usize = 0;
    while at < params.len()
        invariant
            at <= params.len(),
        decreases params.len() - at,
    {
        if params[at].0.as_str() == "header" {
            sig_header = Some(params[at].1.clone().into_bytes());
        } else if params[at].0.as_str() == "prefix" {
            prefix = params[at].1.clone().into_bytes();
        } else if params[at].0.as_str() == "digest" {
            if params[at].1.as_str() == "sha256" {
                use_sha1 = false;
                digest_set = true;
            } else if params[at].1.as_str() == "sha1" {
                use_sha1 = true;
                digest_set = true;
            } else {
                return Some(Answer::Refused);
            }
        } else if params[at].0.as_str() == "signed_time_header" {
            time_header = Some(params[at].1.clone().into_bytes());
        }
        at = at + 1;
    }
    let sig_header = match sig_header {
        Some(h) => h,
        None => return Some(Answer::Refused),
    };
    if !digest_set || secrets.len() != 1 {
        return Some(Answer::Refused);
    }
    let presented_raw = match find_unique_header(&request.headers, &sig_header) {
        Some(v) => v,
        None => return Some(Answer::Refused),
    };
    if presented_raw.len() < prefix.len() {
        return Some(Answer::Refused);
    }
    let mut p: usize = 0;
    while p < prefix.len()
        invariant
            p <= prefix.len(),
            prefix.len() <= presented_raw.len(),
        decreases prefix.len() - p,
    {
        if presented_raw[p] != prefix[p] {
            return Some(Answer::Refused);
        }
        p = p + 1;
    }
    let mut presented_hex: Vec<u8> = Vec::new();
    let mut q: usize = prefix.len();
    while q < presented_raw.len()
        invariant
            q <= presented_raw.len(),
        decreases presented_raw.len() - q,
    {
        presented_hex.push(ascii_lower(presented_raw[q]));
        q = q + 1;
    }
    let mut signed_at_ms: Option<i64> = None;
    let payload: Vec<u8> = match time_header {
        Some(th) => {
            let raw_ts = match find_unique_header(&request.headers, &th) {
                Some(v) => v,
                None => return Some(Answer::Refused),
            };
            let secs = match parse_u64_ascii(&raw_ts) {
                Some(s) => s,
                None => return Some(Answer::Refused),
            };
            if secs > 9_000_000_000_000i64 {
                return Some(Answer::Refused);
            }
            signed_at_ms = Some(secs * 1000);
            let mut msg: Vec<u8> = Vec::new();
            let mut i: usize = 0;
            while i < raw_ts.len()
                invariant
                    i <= raw_ts.len(),
                decreases raw_ts.len() - i,
            {
                msg.push(raw_ts[i]);
                i = i + 1;
            }
            msg.push(b'.');
            let mut j: usize = 0;
            while j < request.body.len()
                invariant
                    j <= request.body.len(),
                decreases request.body.len() - j,
            {
                msg.push(request.body[j]);
                j = j + 1;
            }
            msg
        }
        None => request.body,
    };
    let digest = match hmac(use_sha1, &secrets[0].1, &payload) {
        Some(d) => d,
        None => return Some(Answer::Refused),
    };
    let expected_hex = hex_encode(&digest);
    if ct_eq(&presented_hex, &expected_hex) {
        match signed_at_ms {
            Some(ms) => Some(Answer::VerifiedAt(ms)),
            None => Some(Answer::Verified),
        }
    } else {
        Some(Answer::Refused)
    }
}
