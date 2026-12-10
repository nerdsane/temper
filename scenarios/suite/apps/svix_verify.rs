// Svix / Standard Webhooks verifying middleware (S-DOOR-05, S-DOOR-10, Tensorlake webhook format):
// Strips `whsec_` and base64-decodes each opened secret in `secrets`, computes HMAC-SHA256 over
// `<svix-id>.<svix-timestamp>.<body>`, base64-encodes as `v1,<base64>`, checks constant-time
// equality against any space-separated entry in `svix-signature`, and returns `VerifiedAt(ts * 1000)`.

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
    push_be_u32(&mut padded, ((bit_len >> 32) & 0xffff_ffffu64) as u32);
    push_be_u32(&mut padded, (bit_len & 0xffff_ffffu64) as u32);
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
            w.push(add2(add2(w[t - 16], s0), add2(w[t - 7], s1)));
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

fn hmac_sha256(key: &Vec<u8>, msg: &Vec<u8>) -> (out: Option<Vec<u8>>)
    ensures
        match out {
            Some(d) => d.len() == 32,
            None => true,
        },
{
    if key.len() > 0x1fff_ffffusize || msg.len() > 0x1fff_ff00usize {
        return None;
    }
    let mut block_key: Vec<u8> = Vec::new();
    if key.len() > 64 {
        let hashed = sha256(key);
        let mut i: usize = 0;
        while i < 32
            invariant
                i <= 32,
                hashed.len() == 32,
                block_key.len() == i,
            decreases 32 - i,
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
    let inner_hash = sha256(&inner_in);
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
    while m < 32
        invariant
            m <= 32,
            inner_hash.len() == 32,
            outer_in.len() == 64 + m,
        decreases 32 - m,
    {
        outer_in.push(inner_hash[m]);
        m = m + 1;
    }
    Some(sha256(&outer_in))
}

fn b64_enc_char(v: u8) -> (out: u8) {
    let v = v & 0x3fu8;
    if v < 26 {
        b'A' + v
    } else if v < 52 {
        b'a' + (v - 26)
    } else if v < 62 {
        b'0' + (v - 52)
    } else if v == 62 {
        b'+'
    } else {
        b'/'
    }
}

fn b64_dec_char(c: u8) -> (out: Option<u8>)
    ensures
        match out {
            Some(v) => v < 64,
            None => true,
        },
{
    if c >= b'A' && c <= b'Z' {
        Some(c - b'A')
    } else if c >= b'a' && c <= b'z' {
        Some(c - b'a' + 26)
    } else if c >= b'0' && c <= b'9' {
        Some(c - b'0' + 52)
    } else if c == b'+' {
        Some(62)
    } else if c == b'/' {
        Some(63)
    } else {
        None
    }
}

fn decode_whsec_secret(secret: &Vec<u8>) -> (out: Option<Vec<u8>>) {
    // Strip `whsec_` prefix and base64-decode the remainder.
    if secret.len() < 10 {
        return None;
    }
    if secret[0] != b'w' || secret[1] != b'h' || secret[2] != b's' || secret[3] != b'e' || secret[4] != b'c' || secret[5] != b'_' {
        return None;
    }
    let rem_len = secret.len() - 6;
    if rem_len % 4 != 0 {
        return None;
    }
    let groups = rem_len / 4;
    let mut raw: Vec<u8> = Vec::new();
    let mut g: usize = 0;
    while g < groups
        invariant
            g <= groups,
            secret.len() == 6 + groups * 4,
        decreases groups - g,
    {
        let at = 6 + g * 4;
        let c0 = secret[at];
        let c1 = secret[at + 1];
        let c2 = secret[at + 2];
        let c3 = secret[at + 3];
        let v0 = match b64_dec_char(c0) { Some(v) => v, None => return None };
        let v1 = match b64_dec_char(c1) { Some(v) => v, None => return None };
        if c2 == b'=' {
            if c3 != b'=' || g + 1 != groups {
                return None;
            }
            raw.push((v0 << 2) | (v1 >> 4));
        } else if c3 == b'=' {
            if g + 1 != groups {
                return None;
            }
            let v2 = match b64_dec_char(c2) { Some(v) => v, None => return None };
            raw.push((v0 << 2) | (v1 >> 4));
            raw.push(((v1 & 0x0fu8) << 4) | (v2 >> 2));
        } else {
            let v2 = match b64_dec_char(c2) { Some(v) => v, None => return None };
            let v3 = match b64_dec_char(c3) { Some(v) => v, None => return None };
            raw.push((v0 << 2) | (v1 >> 4));
            raw.push(((v1 & 0x0fu8) << 4) | (v2 >> 2));
            raw.push(((v2 & 0x03u8) << 6) | v3);
        }
        g = g + 1;
    }
    Some(raw)
}

fn encode_v1_b64_32(digest: &Vec<u8>) -> (out: Vec<u8>)
    requires
        digest.len() == 32,
{
    let mut out: Vec<u8> = Vec::new();
    out.push(b'v');
    out.push(b'1');
    out.push(b',');
    let mut g: usize = 0;
    while g < 10
        invariant
            g <= 10,
            digest.len() == 32,
        decreases 10 - g,
    {
        let b0 = digest[g * 3];
        let b1 = digest[g * 3 + 1];
        let b2 = digest[g * 3 + 2];
        out.push(b64_enc_char(b0 >> 2));
        out.push(b64_enc_char(((b0 & 0x03u8) << 4) | (b1 >> 4)));
        out.push(b64_enc_char(((b1 & 0x0fu8) << 2) | (b2 >> 6)));
        out.push(b64_enc_char(b2 & 0x3fu8));
        g = g + 1;
    }
    let b30 = digest[30];
    let b31 = digest[31];
    out.push(b64_enc_char(b30 >> 2));
    out.push(b64_enc_char(((b30 & 0x03u8) << 4) | (b31 >> 4)));
    out.push(b64_enc_char((b31 & 0x0fu8) << 2));
    out.push(b'=');
    out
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
    let Input { request, params: _, secrets, now: _ } = input;
    if secrets.len() == 0 {
        return Some(Answer::Refused);
    }
    let mut id_name = String::new();
    id_name.push_str("svix-id");
    let mut ts_name = String::new();
    ts_name.push_str("svix-timestamp");
    let mut sig_name = String::new();
    sig_name.push_str("svix-signature");
    let svix_id = match find_unique_header(&request.headers, &id_name.into_bytes()) {
        Some(v) if v.len() > 0 => v,
        _ => return Some(Answer::Refused),
    };
    let svix_ts = match find_unique_header(&request.headers, &ts_name.into_bytes()) {
        Some(v) => v,
        None => return Some(Answer::Refused),
    };
    let svix_sig = match find_unique_header(&request.headers, &sig_name.into_bytes()) {
        Some(v) => v,
        None => return Some(Answer::Refused),
    };
    let secs = match parse_u64_ascii(&svix_ts) {
        Some(s) => s,
        None => return Some(Answer::Refused),
    };
    if secs > 9_000_000_000_000i64 {
        return Some(Answer::Refused);
    }
    // Split space-separated signatures from `svix-signature`.
    let mut presented: Vec<Vec<u8>> = Vec::new();
    let mut pos: usize = 0;
    while pos < svix_sig.len()
        invariant
            pos <= svix_sig.len(),
        decreases svix_sig.len() - pos,
    {
        if svix_sig[pos] == b' ' {
            pos = pos + 1;
        } else {
            let start = pos;
            pos = pos + 1;
            while pos < svix_sig.len() && svix_sig[pos] != b' '
                invariant
                    start < pos && pos <= svix_sig.len(),
                decreases svix_sig.len() - pos,
            {
                pos = pos + 1;
            }
            let mut tok: Vec<u8> = Vec::new();
            let mut c = start;
            while c < pos
                invariant
                    start <= c && c <= pos && pos <= svix_sig.len(),
                decreases pos - c,
            {
                tok.push(svix_sig[c]);
                c = c + 1;
            }
            presented.push(tok);
        }
    }
    if presented.len() == 0 {
        return Some(Answer::Refused);
    }
    // Signed content: `<svix-id>.<svix-timestamp>.<body>`.
    let mut payload: Vec<u8> = Vec::new();
    let mut i: usize = 0;
    while i < svix_id.len()
        invariant
            i <= svix_id.len(),
        decreases svix_id.len() - i,
    {
        payload.push(svix_id[i]);
        i = i + 1;
    }
    payload.push(b'.');
    let mut j: usize = 0;
    while j < svix_ts.len()
        invariant
            j <= svix_ts.len(),
        decreases svix_ts.len() - j,
    {
        payload.push(svix_ts[j]);
        j = j + 1;
    }
    payload.push(b'.');
    let mut k: usize = 0;
    while k < request.body.len()
        invariant
            k <= request.body.len(),
        decreases request.body.len() - k,
    {
        payload.push(request.body[k]);
        k = k + 1;
    }
    let mut matched = false;
    let mut si: usize = 0;
    while si < secrets.len()
        invariant
            si <= secrets.len(),
        decreases secrets.len() - si,
    {
        if let Some(raw_key) = decode_whsec_secret(&secrets[si].1) {
            if let Some(digest) = hmac_sha256(&raw_key, &payload) {
                let expected = encode_v1_b64_32(&digest);
                let mut pi: usize = 0;
                while pi < presented.len()
                    invariant
                        pi <= presented.len(),
                    decreases presented.len() - pi,
                {
                    if ct_eq(&presented[pi], &expected) {
                        matched = true;
                    }
                    pi = pi + 1;
                }
            }
        }
        si = si + 1;
    }
    if matched {
        Some(Answer::VerifiedAt(secs * 1000))
    } else {
        Some(Answer::Refused)
    }
}
