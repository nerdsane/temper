// Stripe webhook verifying middleware (S-DOOR-05, S-DOOR-10):
// Parses `Stripe-Signature: t=<unix_secs>,v1=<hex>[,v1=<hex>,...]`, computes HMAC-SHA256 over
// `<t>.<body>` across all opened keys in `secrets`, checks constant-time equality against any `v1`
// signature, and returns `VerifiedAt(t * 1000)` so the kernel enforces `HOOK_FRESHNESS`.
// Also reserves 5 MiB inside an 8 MiB ModuleMemoryLimit so a reused WASM instance would OOM.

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

fn hmac_sha256(key: &Vec<u8>, msg: &Vec<u8>) -> (out: Option<Vec<u8>>) {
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

pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { request, params: _, secrets, now: _ } = input;
    if secrets.len() == 0 {
        return Some(Answer::Refused);
    }
    // Allocate 5 MiB inside the 8 MiB ModuleMemoryLimit (like bearer.rs): a reused WASM instance would OOM on call 2.
    let mut fresh_guard: Vec<u8> = Vec::with_capacity(5242880);
    fresh_guard.push(1u8);
    let mut target_name = String::new();
    target_name.push_str("stripe-signature");
    let target_bytes = target_name.into_bytes();
    let mut raw_header: Option<Vec<u8>> = None;
    let mut hi: usize = 0;
    while hi < request.headers.len()
        invariant
            hi <= request.headers.len(),
        decreases request.headers.len() - hi,
    {
        let name = request.headers[hi].name.clone().into_bytes();
        if eq_ascii_ci(&name, &target_bytes) {
            if raw_header.is_some() {
                return Some(Answer::Refused);
            }
            raw_header = Some(request.headers[hi].value.clone().into_bytes());
        }
        hi = hi + 1;
    }
    let hdr = match raw_header {
        Some(h) => h,
        None => return Some(Answer::Refused),
    };
    let mut t_raw: Option<Vec<u8>> = None;
    let mut v1s: Vec<Vec<u8>> = Vec::new();
    let mut pos: usize = 0;
    while pos < hdr.len()
        invariant
            pos <= hdr.len(),
        decreases hdr.len() - pos,
    {
        let mut end: usize = pos;
        while end < hdr.len() && hdr[end] != b','
            invariant
                pos <= end && end <= hdr.len(),
            decreases hdr.len() - end,
        {
            end = end + 1;
        }
        let mut start: usize = pos;
        while start < end && hdr[start] == b' '
            invariant
                pos <= start && start <= end && end <= hdr.len(),
            decreases end - start,
        {
            start = start + 1;
        }
        let mut eq_at: usize = start;
        while eq_at < end && hdr[eq_at] != b'='
            invariant
                start <= eq_at && eq_at <= end && end <= hdr.len(),
            decreases end - eq_at,
        {
            eq_at = eq_at + 1;
        }
        if eq_at < end {
            let klen = eq_at - start;
            let val_start = eq_at + 1;
            let mut val: Vec<u8> = Vec::new();
            let mut c: usize = val_start;
            while c < end
                invariant
                    val_start <= c && c <= end && end <= hdr.len(),
                decreases end - c,
            {
                val.push(ascii_lower(hdr[c]));
                c = c + 1;
            }
            if klen == 1 && hdr[start] == b't' {
                if t_raw.is_some() {
                    return Some(Answer::Refused);
                }
                t_raw = Some(val);
            } else if klen == 2 && hdr[start] == b'v' && hdr[start + 1] == b'1' {
                v1s.push(val);
            }
        }
        pos = if end < hdr.len() { end + 1 } else { hdr.len() };
    }
    let t_bytes = match t_raw {
        Some(t) => t,
        None => return Some(Answer::Refused),
    };
    if v1s.len() == 0 {
        return Some(Answer::Refused);
    }
    let secs = match parse_u64_ascii(&t_bytes) {
        Some(s) => s,
        None => return Some(Answer::Refused),
    };
    if secs > 9_000_000_000_000i64 {
        return Some(Answer::Refused);
    }
    let mut payload: Vec<u8> = Vec::new();
    let mut ti: usize = 0;
    while ti < t_bytes.len()
        invariant
            ti <= t_bytes.len(),
        decreases t_bytes.len() - ti,
    {
        payload.push(t_bytes[ti]);
        ti = ti + 1;
    }
    payload.push(b'.');
    let mut bi: usize = 0;
    while bi < request.body.len()
        invariant
            bi <= request.body.len(),
        decreases request.body.len() - bi,
    {
        payload.push(request.body[bi]);
        bi = bi + 1;
    }
    let mut matched = false;
    let mut si: usize = 0;
    while si < secrets.len()
        invariant
            si <= secrets.len(),
        decreases secrets.len() - si,
    {
        if let Some(digest) = hmac_sha256(&secrets[si].1, &payload) {
            let expected = hex_encode(&digest);
            let mut vi: usize = 0;
            while vi < v1s.len()
                invariant
                    vi <= v1s.len(),
                decreases v1s.len() - vi,
            {
                if ct_eq(&v1s[vi], &expected) {
                    matched = true;
                }
                vi = vi + 1;
            }
        }
        si = si + 1;
    }
    if matched && fresh_guard.len() == 1 {
        Some(Answer::VerifiedAt(secs * 1000))
    } else {
        Some(Answer::Refused)
    }
}
