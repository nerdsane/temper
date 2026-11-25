//! Guest kits: Verus source a module may start from instead of carrying it. A module's first lines name kits by the
//! sha256 of their text, one `// temper-guest-kit-sha256: <hex>` line each, and its own source follows. Admission's
//! source scan, Verus and rustc read the kits in that order and then the body, so a kit is proved with each module that
//! uses it and nothing of it is trusted. The bundle holds the short source, whose hash (the contract's `source_hash`)
//! covers the lines that name the kits, and so the kits' bytes. A kit is never edited: a changed kit is a new entry
//! here, so each pin keeps naming the bytes it was proved with.

use std::borrow::Cow;

use temper_check::gate::ModuleStepFailed;
use temper_ir::hash::sha256;

const NAMES_A_KIT: &str = "// temper-guest-kit-sha256: ";

/// Each kit a module may name, by the name its pin line is made from. A kit may use one named before it.
const KITS: [(&str, &str); 1] = [("json-calendar-v1", JSON_CALENDAR_V1)];

/// The line a module starts with to name this kit, if admission holds one of that name.
pub fn pin_line(name: &str) -> Option<String> {
    let (_, kit) = KITS.iter().find(|(called, _)| *called == name)?;
    Some(format!("{NAMES_A_KIT}{}\n", sha256(kit.as_bytes()).hex()))
}

/// The source the tools read of this one: the kits its first lines name, in order, and then the rest, or itself when it
/// names none.
pub fn expanded(source: &str) -> Result<Cow<'_, str>, ModuleStepFailed> {
    let mut rest = source;
    let mut kits = String::new();
    while let Some(named) = rest.strip_prefix(NAMES_A_KIT) {
        let (digest, body) = named
            .split_once('\n')
            .ok_or(ModuleStepFailed::Source("guest kit declaration has no module body"))?;
        let (_, kit) = KITS
            .iter()
            .find(|(_, kit)| sha256(kit.as_bytes()).hex() == digest)
            .ok_or(ModuleStepFailed::Source("unknown guest kit hash"))?;
        kits.push_str(kit);
        kits.push('\n');
        rest = body;
    }
    if kits.is_empty() {
        return Ok(Cow::Borrowed(source));
    }
    Ok(Cow::Owned(format!("{kits}{rest}")))
}

/// JSON as V1's serde_json read and wrote it, and calendar days, as 13 of Axia's modules each held them word for word
/// (t-v2-app-ergonomics).
const JSON_CALENDAR_V1: &str = r#"// ---- JSON as V1's serde_json read and wrote it, by hand: a V2 module holds no serde. A number and a string keep their
// raw text (a string's between its quotes, its escapes as written), so what is written back is what was read; `text_of`
// gives a string's own text, unescaped, where V1 compared or measured it.

pub enum J {
    Null,
    Bool(bool),
    Num(Vec<u8>),
    Str(Vec<u8>),
    Arr(Vec<J>),
    Obj(Vec<Member>),
}

pub struct Member {
    pub key: Vec<u8>,
    pub value: J,
}

// How deep a value may nest: deeper than any record of Axia's holds. A deeper value reads as not JSON.
pub const DEPTH: u64 = 24;

fn is_ws(c: u8) -> bool {
    c == 32 || c == 9 || c == 10 || c == 13
}

fn ws(b: &[u8], from: usize) -> (r: usize)
    requires from <= b.len(),
    ensures from <= r <= b.len(),
{
    let mut k = from;
    while k < b.len() && is_ws(b[k])
        invariant from <= k <= b.len(),
        decreases b.len() - k,
    {
        k = k + 1;
    }
    k
}

// The raw text of the string that opens at `from` (its quote), and where it ends, past its closing quote.
fn read_str(b: &[u8], from: usize) -> (r: Option<(Vec<u8>, usize)>)
    requires from <= b.len(),
    ensures r matches Some(p) ==> from < p.1 && p.1 <= b.len(),
{
    if from >= b.len() || b[from] != 34 {
        return None;
    }
    let mut out: Vec<u8> = Vec::new();
    let mut k = from + 1;
    while k < b.len()
        invariant from < k <= b.len(),
        decreases b.len() - k,
    {
        let c = b[k];
        if c == 34 {
            return Some((out, k + 1));
        }
        if c == 92 {
            if k + 1 >= b.len() {
                return None;
            }
            out.push(c);
            out.push(b[k + 1]);
            k = k + 2;
        } else {
            out.push(c);
            k = k + 1;
        }
    }
    None
}

fn is_num_byte(c: u8) -> bool {
    (c >= 48 && c <= 57) || c == 45 || c == 43 || c == 46 || c == 101 || c == 69
}

fn same_at(b: &[u8], at: usize, word: &[u8]) -> (r: bool)
    ensures r ==> at + word.len() <= b.len(),
{
    let n = word.len();
    if at > b.len() || n > b.len() - at {
        return false;
    }
    let mut j: usize = 0;
    while j < n
        invariant n == word.len(), at + n <= b.len(), j <= n,
        decreases n - j,
    {
        if b[at + j] != word[j] {
            return false;
        }
        j = j + 1;
    }
    true
}

// One value from `from`, past the whitespace before it, and where it ends.
fn read_value(b: &[u8], from: usize, depth: u64) -> (r: Option<(J, usize)>)
    requires from <= b.len(),
    ensures r matches Some(p) ==> from < p.1 && p.1 <= b.len(),
    decreases depth,
{
    let k = ws(b, from);
    if k >= b.len() {
        return None;
    }
    let c = b[k];
    if c == 34 {
        match read_str(b, k) {
            Some(p) => {
                let (s, e) = p;
                Some((J::Str(s), e))
            }
            None => None,
        }
    } else if c == 123 {
        if depth == 0 {
            return None;
        }
        let mut members: Vec<Member> = Vec::new();
        let mut at = ws(b, k + 1);
        if at < b.len() && b[at] == 125 {
            return Some((J::Obj(members), at + 1));
        }
        while at < b.len()
            invariant from <= k, k < at <= b.len(), depth > 0,
            decreases b.len() - at,
        {
            let (key, after_key) = match read_str(b, at) {
                Some(p) => p,
                None => return None,
            };
            let colon = ws(b, after_key);
            if colon >= b.len() || b[colon] != 58 {
                return None;
            }
            let (value, after_value) = match read_value(b, colon + 1, depth - 1) {
                Some(p) => p,
                None => return None,
            };
            members.push(Member { key, value });
            let next = ws(b, after_value);
            if next >= b.len() {
                return None;
            }
            if b[next] == 125 {
                return Some((J::Obj(members), next + 1));
            }
            if b[next] != 44 {
                return None;
            }
            at = ws(b, next + 1);
        }
        None
    } else if c == 91 {
        if depth == 0 {
            return None;
        }
        let mut items: Vec<J> = Vec::new();
        let mut at = ws(b, k + 1);
        if at < b.len() && b[at] == 93 {
            return Some((J::Arr(items), at + 1));
        }
        while at < b.len()
            invariant from <= k, k < at <= b.len(), depth > 0,
            decreases b.len() - at,
        {
            let (value, after_value) = match read_value(b, at, depth - 1) {
                Some(p) => p,
                None => return None,
            };
            items.push(value);
            let next = ws(b, after_value);
            if next >= b.len() {
                return None;
            }
            if b[next] == 93 {
                return Some((J::Arr(items), next + 1));
            }
            if b[next] != 44 {
                return None;
            }
            at = ws(b, next + 1);
        }
        None
    } else if same_at(b, k, b"true") {
        Some((J::Bool(true), k + 4))
    } else if same_at(b, k, b"false") {
        Some((J::Bool(false), k + 5))
    } else if same_at(b, k, b"null") {
        Some((J::Null, k + 4))
    } else if is_num_byte(c) {
        let mut out: Vec<u8> = Vec::new();
        let mut e = k;
        while e < b.len() && is_num_byte(b[e])
            invariant k <= e <= b.len(),
            decreases b.len() - e,
        {
            out.push(b[e]);
            e = e + 1;
        }
        if e == k {
            return None;
        }
        Some((J::Num(out), e))
    } else {
        None
    }
}

// The whole text as one JSON value, or none where V1's serde_json::from_str would have refused it.
pub fn parse(text: &String) -> Option<J> {
    let b = text.as_bytes();
    match read_value(b, 0, DEPTH) {
        Some(p) => {
            let (v, e) = p;
            if ws(b, e) == b.len() { Some(v) } else { None }
        }
        None => None,
    }
}

pub fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let n = a.len();
    let mut k: usize = 0;
    while k < n
        invariant n == a.len(), n == b.len(), k <= n,
        decreases n - k,
    {
        if a[k] != b[k] {
            return false;
        }
        k = k + 1;
    }
    true
}

// Where a member of this key is, the first, as serde_json's map keeps one of each key (the last written wins: see
// `read_obj`, which keeps the last of a key twice read).
pub fn find_key(members: &Vec<Member>, key: &[u8]) -> (r: Option<usize>)
    ensures r matches Some(i) ==> i < members.len(),
{
    let n = members.len();
    let mut found: Option<usize> = None;
    let mut k: usize = 0;
    while k < n
        invariant n == members.len(), k <= n, found matches Some(i) ==> i < n,
        decreases n - k,
    {
        if same(members[k].key.as_slice(), key) {
            found = Some(k);
        }
        k = k + 1;
    }
    found
}

// The member's value, where `v` is an object holding the key: V1's `v["key"]`.
pub fn field<'a>(v: &'a J, key: &[u8]) -> Option<&'a J> {
    match v {
        J::Obj(members) => match find_key(members, key) {
            Some(i) => Some(&members[i].value),
            None => None,
        },
        _ => None,
    }
}

// V1's `.as_str()`: a string's raw text.
pub fn raw_str<'a>(v: Option<&'a J>) -> Option<&'a Vec<u8>> {
    match v {
        Some(J::Str(s)) => Some(s),
        _ => None,
    }
}

pub fn as_bool(v: Option<&J>) -> Option<bool> {
    match v {
        Some(J::Bool(x)) => Some(*x),
        _ => None,
    }
}

// V1's `.as_i64()`: a number written as an integer that fits an i64.
pub fn as_i64(v: Option<&J>) -> Option<i64> {
    match v {
        Some(J::Num(raw)) => int_of(raw.as_slice()),
        _ => None,
    }
}

pub fn int_of(b: &[u8]) -> Option<i64> {
    let n = b.len();
    if n == 0 {
        return None;
    }
    let negative = b[0] == 45;
    let mut k: usize = if negative { 1 } else { 0 };
    if k >= n {
        return None;
    }
    let mut v: i128 = 0;
    while k < n
        invariant n == b.len(), k <= n, 0 <= v <= 9_223_372_036_854_775_808,
        decreases n - k,
    {
        let c = b[k];
        if c < 48 || c > 57 {
            return None;
        }
        let next = v * 10 + ((c - 48) as i128);
        if next > 9_223_372_036_854_775_808 {
            return None;
        }
        v = next;
        k = k + 1;
    }
    if negative {
        Some((0 - v) as i64)
    } else if v > 9_223_372_036_854_775_807 {
        None
    } else {
        Some(v as i64)
    }
}

// V1's `.as_f64()`: any number, as serde_json reads it.
pub fn as_f64(v: Option<&J>) -> Option<f64> {
    match v {
        Some(J::Num(raw)) => f64_of(raw.as_slice()),
        _ => None,
    }
}

pub fn f64_of(b: &[u8]) -> Option<f64> {
    let mut copy: Vec<u8> = Vec::new();
    let n = b.len();
    let mut k: usize = 0;
    while k < n
        invariant n == b.len(), k <= n,
        decreases n - k,
    {
        copy.push(b[k]);
        k = k + 1;
    }
    let text = match String::from_utf8(copy) {
        Ok(t) => t,
        Err(_) => return None,
    };
    match <f64 as core::str::FromStr>::from_str(text.as_str()) {
        Ok(x) => if x.is_finite() { Some(x) } else { None },
        Err(_) => None,
    }
}

fn hex(c: u8) -> (r: Option<u32>)
    ensures r matches Some(x) ==> x < 16,
{
    if c >= 48 && c <= 57 {
        Some((c - 48) as u32)
    } else if c >= 97 && c <= 102 {
        Some((c - 87) as u32)
    } else if c >= 65 && c <= 70 {
        Some((c - 55) as u32)
    } else {
        None
    }
}

fn hex4(b: &[u8], at: usize) -> (r: Option<u32>)
    ensures r matches Some(x) ==> x < 65536 && at + 4 <= b.len(),
{
    if at > b.len() || b.len() - at < 4 {
        return None;
    }
    let a = match hex(b[at]) { Some(x) => x, None => return None };
    let c = match hex(b[at + 1]) { Some(x) => x, None => return None };
    let d = match hex(b[at + 2]) { Some(x) => x, None => return None };
    let e = match hex(b[at + 3]) { Some(x) => x, None => return None };
    Some(a * 4096 + c * 256 + d * 16 + e)
}

fn push_utf8(out: &mut Vec<u8>, cp: u32)
    requires cp < 0x110000,
{
    if cp < 0x80 {
        out.push(cp as u8);
    } else if cp < 0x800 {
        out.push((0xC0 + cp / 64) as u8);
        out.push((0x80 + cp % 64) as u8);
    } else if cp < 0x10000 {
        out.push((0xE0 + cp / 4096) as u8);
        out.push((0x80 + (cp / 64) % 64) as u8);
        out.push((0x80 + cp % 64) as u8);
    } else {
        out.push((0xF0 + cp / 262144) as u8);
        out.push((0x80 + (cp / 4096) % 64) as u8);
        out.push((0x80 + (cp / 64) % 64) as u8);
        out.push((0x80 + cp % 64) as u8);
    }
}

// A string's own text from its raw text: every escape JSON has, a lone surrogate as U+FFFD as serde_json's lossy
// reading would not take (it refuses the whole document; Axia's records hold none).
pub fn unescape(b: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let n = b.len();
    let mut k: usize = 0;
    while k < n
        invariant n == b.len(), k <= n,
        decreases n - k,
    {
        let c = b[k];
        if c != 92 || k + 1 >= n {
            out.push(c);
            k = k + 1;
        } else {
            let e = b[k + 1];
            if e == 117 {
                match hex4(b, k + 2) {
                    Some(u) => {
                        if u >= 0xD800 && u < 0xDC00 && n - k > 7 && b[k + 6] == 92 && b[k + 7] == 117 {
                            match hex4(b, k + 8) {
                                Some(l) => {
                                    if l >= 0xDC00 && l < 0xE000 {
                                        push_utf8(&mut out, 0x10000 + (u - 0xD800) * 1024 + (l - 0xDC00));
                                        k = k + 12;
                                    } else {
                                        push_utf8(&mut out, 0xFFFD);
                                        k = k + 6;
                                    }
                                }
                                None => {
                                    push_utf8(&mut out, 0xFFFD);
                                    k = k + 6;
                                }
                            }
                        } else if u >= 0xD800 && u < 0xE000 {
                            push_utf8(&mut out, 0xFFFD);
                            k = k + 6;
                        } else {
                            push_utf8(&mut out, u);
                            k = k + 6;
                        }
                    }
                    None => {
                        out.push(e);
                        k = k + 2;
                    }
                }
            } else {
                let plain = if e == 110 { 10 } else if e == 116 { 9 } else if e == 114 { 13 } else if e == 98 { 8 }
                    else if e == 102 { 12 } else { e };
                out.push(plain);
                k = k + 2;
            }
            if k > n {
                k = n;
            }
        }
    }
    out
}

pub fn text_of(raw: &Vec<u8>) -> String {
    match String::from_utf8(unescape(raw.as_slice())) {
        Ok(t) => t,
        Err(_) => String::new(),
    }
}

// ---- writing JSON

pub fn push_all(out: &mut Vec<u8>, b: &[u8]) {
    let n = b.len();
    let mut k: usize = 0;
    while k < n
        invariant n == b.len(), k <= n,
        decreases n - k,
    {
        out.push(b[k]);
        k = k + 1;
    }
}

// A text as a JSON string's raw text, escaped as serde_json escapes it.
pub fn escaped(b: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let n = b.len();
    let mut k: usize = 0;
    while k < n
        invariant n == b.len(), k <= n,
        decreases n - k,
    {
        let c = b[k];
        if c == 34 {
            out.push(92);
            out.push(34);
        } else if c == 92 {
            out.push(92);
            out.push(92);
        } else if c == 10 {
            out.push(92);
            out.push(110);
        } else if c == 13 {
            out.push(92);
            out.push(114);
        } else if c == 9 {
            out.push(92);
            out.push(116);
        } else if c == 8 {
            out.push(92);
            out.push(98);
        } else if c == 12 {
            out.push(92);
            out.push(102);
        } else if c < 32 {
            push_all(&mut out, b"\\u00");
            out.push(if c / 16 < 10 { 48 + c / 16 } else { 87 + c / 16 });
            out.push(if c % 16 < 10 { 48 + c % 16 } else { 87 + c % 16 });
        } else {
            out.push(c);
        }
        k = k + 1;
    }
    out
}

pub fn s(text: &str) -> J {
    J::Str(escaped(text.as_bytes()))
}

pub fn st(text: &String) -> J {
    J::Str(escaped(text.as_bytes()))
}

pub fn push_int(out: &mut Vec<u8>, n: i64) {
    let mut v: i128 = n as i128;
    if v < 0 {
        out.push(45);
        v = 0 - v;
    }
    let mut digits: Vec<u8> = Vec::new();
    if v == 0 {
        digits.push(48);
    }
    while v > 0
        invariant v >= 0,
        decreases v,
    {
        digits.push((48 + v % 10) as u8);
        v = v / 10;
    }
    let mut k = digits.len();
    while k > 0
        invariant k <= digits.len(),
        decreases k,
    {
        k = k - 1;
        out.push(digits[k]);
    }
}

pub fn int(n: i64) -> J {
    let mut out: Vec<u8> = Vec::new();
    push_int(&mut out, n);
    J::Num(out)
}

// A float as serde_json writes one that holds `places` decimals or fewer (V1's r2, r4 and r6 values, and a delta in
// hundredths): its shortest decimal, with ".0" when it is whole. Non-finite is null, as serde_json writes it.
pub fn dec(x: f64, places: u32) -> J
    requires places <= 9,
{
    if !x.is_finite() {
        return J::Null;
    }
    let scale: i64 = if places == 0 { 1 } else if places == 1 { 10 } else if places == 2 { 100 } else if places == 3 { 1000 }
        else if places == 4 { 10_000 } else if places == 5 { 100_000 } else if places == 6 { 1_000_000 }
        else if places == 7 { 10_000_000 } else if places == 8 { 100_000_000 } else { 1_000_000_000 };
    let scaled = (x * (scale as f64)).round();
    if !(scaled > -9.0e18 && scaled < 9.0e18) {
        return J::Num(float_text_wide(x));
    }
    let n = scaled as i64;
    let mut out: Vec<u8> = Vec::new();
    let negative = n < 0 || (n == 0 && x.is_sign_negative() && x != 0.0);
    let m: i128 = if n < 0 { 0 - (n as i128) } else { n as i128 };
    if negative && m > 0 {
        out.push(45);
    }
    let whole = m / (scale as i128);
    let mut frac = m % (scale as i128);
    push_int(&mut out, if whole > 9_000_000_000_000_000_000 { 9_000_000_000_000_000_000 } else { whole as i64 });
    out.push(46);
    if frac == 0 {
        out.push(48);
        return J::Num(out);
    }
    let mut digits: Vec<u8> = Vec::new();
    let mut q: u32 = 0;
    while q < places
        invariant q <= places, frac >= 0,
        decreases places - q,
    {
        digits.push((48 + frac % 10) as u8);
        frac = frac / 10;
        q = q + 1;
    }
    // digits holds the fraction backwards; drop its trailing zeros, which are its first.
    let mut first: usize = 0;
    while first < digits.len() && digits[first] == 48
        invariant first <= digits.len(),
        decreases digits.len() - first,
    {
        first = first + 1;
    }
    let mut k = digits.len();
    while k > first
        invariant first <= k <= digits.len(),
        decreases k - first,
    {
        k = k - 1;
        out.push(digits[k]);
    }
    J::Num(out)
}

// A float too large for an i64 once scaled: whole, as serde_json writes such a value ("1e20" style is not reached by
// Axia's values; this keeps it a number).
fn float_text_wide(x: f64) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    if x < 0.0 {
        push_all(&mut out, b"-9223372036854775807.0");
    } else {
        push_all(&mut out, b"9223372036854775807.0");
    }
    out
}

pub fn write_into(out: &mut Vec<u8>, v: &J, depth: u64)
    decreases depth,
{
    match v {
        J::Null => push_all(out, b"null"),
        J::Bool(x) => {
            if *x {
                push_all(out, b"true");
            } else {
                push_all(out, b"false");
            }
        }
        J::Num(raw) => push_all(out, raw.as_slice()),
        J::Str(raw) => {
            out.push(34);
            push_all(out, raw.as_slice());
            out.push(34);
        }
        J::Arr(items) => {
            if depth == 0 {
                push_all(out, b"null");
                return;
            }
            out.push(91);
            let n = items.len();
            let mut k: usize = 0;
            while k < n
                invariant n == items.len(), k <= n, depth > 0,
                decreases n - k,
            {
                if k > 0 {
                    out.push(44);
                }
                write_into(out, &items[k], depth - 1);
                k = k + 1;
            }
            out.push(93);
        }
        J::Obj(members) => {
            if depth == 0 {
                push_all(out, b"null");
                return;
            }
            out.push(123);
            let order = key_order(members);
            let n = members.len();
            let m = order.len();
            let mut k: usize = 0;
            let mut wrote = false;
            while k < m
                invariant m == order.len(), n == members.len(), k <= m, depth > 0,
                decreases m - k,
            {
                let i = order[k];
                if i < n {
                    if wrote {
                        out.push(44);
                    }
                    wrote = true;
                    out.push(34);
                    push_all(out, members[i].key.as_slice());
                    out.push(34);
                    out.push(58);
                    write_into(out, &members[i].value, depth - 1);
                }
                k = k + 1;
            }
            out.push(125);
        }
    }
}

// Byte order of two texts, as Rust's String order: -1, 0 or 1.
pub fn cmp(a: &[u8], b: &[u8]) -> (r: i64)
    ensures -1 <= r <= 1,
{
    let n = if a.len() < b.len() { a.len() } else { b.len() };
    let mut k: usize = 0;
    while k < n
        invariant n <= a.len(), n <= b.len(), k <= n,
        decreases n - k,
    {
        if a[k] < b[k] {
            return -1;
        }
        if a[k] > b[k] {
            return 1;
        }
        k = k + 1;
    }
    if a.len() < b.len() { -1 } else if a.len() > b.len() { 1 } else { 0 }
}

// The members in the order serde_json's map writes them: by their keys' own text, one of each key, the last read.
pub fn key_order(members: &Vec<Member>) -> Vec<usize> {
    let n = members.len();
    let mut texts: Vec<Vec<u8>> = Vec::new();
    let mut k: usize = 0;
    while k < n
        invariant n == members.len(), k <= n, texts.len() == k,
        decreases n - k,
    {
        texts.push(unescape(members[k].key.as_slice()));
        k = k + 1;
    }
    let mut order: Vec<usize> = Vec::new();
    let mut k: usize = 0;
    while k < n
        invariant n == members.len(), n == texts.len(), k <= n,
        decreases n - k,
    {
        let m = order.len();
        let mut at: usize = 0;
        let mut replaced = false;
        let mut j: usize = 0;
        while j < m
            invariant m == order.len(), j <= m, at <= j, n == texts.len(), k < n, replaced ==> at < m,
            decreases m - j,
        {
            let oj = order[j];
            if oj < n {
                let c = cmp(texts[oj].as_slice(), texts[k].as_slice());
                if c == 0 {
                    at = j;
                    replaced = true;
                } else if c < 0 && !replaced {
                    at = j + 1;
                }
            }
            j = j + 1;
        }
        if replaced {
            let _old = order.remove(at);
            order.insert(at, k);
        } else {
            order.insert(at, k);
        }
        k = k + 1;
    }
    order
}

// A value's copy, as V1's `.clone()` of a serde_json value.
pub fn copy_j(v: &J, depth: u64) -> J
    decreases depth,
{
    match v {
        J::Null => J::Null,
        J::Bool(x) => J::Bool(*x),
        J::Num(raw) => J::Num(copy_bytes(raw.as_slice())),
        J::Str(raw) => J::Str(copy_bytes(raw.as_slice())),
        J::Arr(items) => {
            if depth == 0 {
                return J::Null;
            }
            let mut out: Vec<J> = Vec::new();
            let n = items.len();
            let mut k: usize = 0;
            while k < n
                invariant n == items.len(), k <= n, depth > 0,
                decreases n - k,
            {
                out.push(copy_j(&items[k], depth - 1));
                k = k + 1;
            }
            J::Arr(out)
        }
        J::Obj(members) => {
            if depth == 0 {
                return J::Null;
            }
            let mut out: Vec<Member> = Vec::new();
            let n = members.len();
            let mut k: usize = 0;
            while k < n
                invariant n == members.len(), k <= n, depth > 0,
                decreases n - k,
            {
                out.push(Member { key: copy_bytes(members[k].key.as_slice()), value: copy_j(&members[k].value, depth - 1) });
                k = k + 1;
            }
            J::Obj(out)
        }
    }
}

pub fn copy_bytes(b: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    push_all(&mut out, b);
    out
}

// V1's `v["key"].clone()`: the member's value, or null.
pub fn take(v: &J, key: &[u8]) -> J {
    match field(v, key) {
        Some(x) => copy_j(x, DEPTH + 2),
        None => J::Null,
    }
}

// V1's cap_str: at most `most` bytes, cut back to a character's start.
pub fn cap(t: &String, most: usize) -> String {
    let b = t.as_bytes();
    if b.len() <= most {
        return text_bytes(b);
    }
    let mut end = most;
    while end > 0 && end < b.len() && b[end] >= 128 && b[end] < 192
        invariant end <= most, most < b.len(),
        decreases end,
    {
        end = end - 1;
    }
    let mut out: Vec<u8> = Vec::new();
    let mut k: usize = 0;
    while k < end
        invariant k <= end, end <= most, most < b.len(),
        decreases end - k,
    {
        out.push(b[k]);
        k = k + 1;
    }
    done(out)
}

pub fn text_bytes(b: &[u8]) -> String {
    done(copy_bytes(b))
}

pub fn to_text(v: &J) -> String {
    let mut out: Vec<u8> = Vec::new();
    write_into(&mut out, v, DEPTH + 2);
    match String::from_utf8(out) {
        Ok(t) => t,
        Err(_) => String::new(),
    }
}

// Sets a member, in its place if the key is there, last otherwise: V1's `v["key"] = value` on an object.
pub fn set(members: &mut Vec<Member>, key: &str, value: J) {
    let k = key.as_bytes();
    match find_key(members, k) {
        Some(i) => {
            let _old = members.remove(i);
            members.insert(i, Member { key: escaped(k), value });
        }
        None => members.push(Member { key: escaped(k), value }),
    }
}

// Sets a member by a key's raw text (as read), normalised as serde_json would write it.
pub fn set_raw(members: &mut Vec<Member>, key_raw: &[u8], value: J) {
    let k = escaped(unescape(key_raw).as_slice());
    match find_key(members, k.as_slice()) {
        Some(i) => {
            let _old = members.remove(i);
            members.insert(i, Member { key: k, value });
        }
        None => members.push(Member { key: k, value }),
    }
}

pub fn obj() -> Vec<Member> {
    Vec::new()
}

pub fn text(b: &Vec<u8>) -> String {
    let mut copy: Vec<u8> = Vec::new();
    push_all(&mut copy, b.as_slice());
    match String::from_utf8(copy) {
        Ok(t) => t,
        Err(_) => String::new(),
    }
}

// ---- dates from a moment, by whole years and months as V1's civil-from-days gives them

fn leap(y: i64) -> (r: bool)
    ensures r == ((y % 4 == 0 && y % 100 != 0) || y % 400 == 0),
{
    let four = y % 4;
    let hundred = y % 100;
    let four_hundred = y % 400;
    (four == 0 && hundred != 0) || four_hundred == 0
}

fn month_days(y: i64, m: i64) -> (r: i64)
    ensures 28 <= r <= 31,
        r == (if m == 2 { if ((y % 4 == 0 && y % 100 != 0) || y % 400 == 0) { 29int } else { 28int } }
            else if m == 4 || m == 6 || m == 9 || m == 11 { 30int } else { 31int }),
{
    if m == 2 {
        if leap(y) { 29 } else { 28 }
    } else if m == 4 || m == 6 || m == 9 || m == 11 {
        30
    } else {
        31
    }
}

// (year, month, day) of a day count from 1970-01-01, for days 0 .. 2_932_896 (to 9999-12-31).
pub fn civil(days: i64) -> (r: (i64, i64, i64))
    ensures 1970 <= r.0 <= 9999, 1 <= r.1 <= 12, 1 <= r.2 <= 31,
{
    let mut left: i64 = if days < 0 { 0 } else if days > 2_932_896 { 2_932_896 } else { days };
    let mut y: i64 = 1970;
    while y < 9999 && left >= (if leap(y) { 366 } else { 365 })
        invariant 1970 <= y <= 9999, 0 <= left <= 2_932_896,
        decreases 9999 - y,
    {
        left = left - (if leap(y) { 366 } else { 365 });
        y = y + 1;
    }
    let mut m: i64 = 1;
    while m < 12 && left >= month_days(y, m)
        invariant 1 <= m <= 12, 0 <= left <= 2_932_896,
        decreases 12 - m,
    {
        left = left - month_days(y, m);
        m = m + 1;
    }
    let d = if left + 1 > 31 { 31 } else { left + 1 };
    (y, m, d)
}

// Day count from 1970-01-01 of a civil date, for years 1970 .. 9999.
pub fn days_from_civil(y: i64, m: i64, d: i64) -> (r: i64)
    requires 1970 <= y <= 9999, 1 <= m <= 12, 1 <= d <= 31,
    ensures 0 <= r <= 3_000_000,
{
    let mut days: i64 = 0;
    let mut yy: i64 = 1970;
    while yy < y
        invariant 1970 <= yy <= y, y <= 9999, 0 <= days <= (yy - 1970) * 366,
        decreases y - yy,
    {
        days = days + (if leap(yy) { 366 } else { 365 });
        yy = yy + 1;
    }
    let mut mm: i64 = 1;
    while mm < m
        invariant 1 <= mm <= m, m <= 12, 1970 <= y <= 9999, 0 <= days <= (y - 1970) * 366 + (mm - 1) * 31,
        decreases m - mm,
    {
        days = days + month_days(y, mm);
        mm = mm + 1;
    }
    days + d - 1
}

// 0 for Sunday .. 6 for Saturday, as V1's `(days + 4).rem_euclid(7)`.
pub fn weekday(days: i64) -> (r: i64)
    requires 0 <= days <= 3_000_000,
    ensures 0 <= r < 7,
{
    (days + 4) % 7
}

fn push2(out: &mut Vec<u8>, n: i64)
    requires 0 <= n <= 99,
{
    out.push((48 + n / 10) as u8);
    out.push((48 + n % 10) as u8);
}

fn push4(out: &mut Vec<u8>, n: i64)
    requires 0 <= n <= 9999,
{
    out.push((48 + n / 1000) as u8);
    out.push((48 + (n / 100) % 10) as u8);
    out.push((48 + (n / 10) % 10) as u8);
    out.push((48 + n % 10) as u8);
}

// The move's commit time, as its UTC parts (V2 hands a module no clock: the move that runs it passes
// utc_year(c.now) .. utc_second(c.now)), each clamped to its range.
pub struct Now {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
}

fn within(x: i64, lo: i64, hi: i64) -> (r: i64)
    requires lo <= hi,
    ensures lo <= r <= hi,
{
    if x < lo { lo } else if x > hi { hi } else { x }
}

pub fn now_of(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> (r: Now)
    ensures 1970 <= r.year <= 9999, 1 <= r.month <= 12, 1 <= r.day <= 31, 0 <= r.hour <= 23, 0 <= r.minute <= 59,
        0 <= r.second <= 59,
{
    Now {
        year: within(year, 1970, 9999),
        month: within(month, 1, 12),
        day: within(day, 1, 31),
        hour: within(hour, 0, 23),
        minute: within(minute, 0, 59),
        second: within(second, 0, 59),
    }
}

// The moment's whole UTC days since 1970-01-01.
pub fn days_now(n: &Now) -> (r: i64)
    requires 1970 <= n.year <= 9999, 1 <= n.month <= 12, 1 <= n.day <= 31,
    ensures 0 <= r <= 3_000_000,
{
    days_from_civil(n.year, n.month, n.day)
}

// "YYYY-MM-DD" of a day count, V1's iso_day.
pub fn iso_day(days: i64) -> String {
    let (y, m, d) = civil(days);
    let mut out: Vec<u8> = Vec::new();
    push4(&mut out, y);
    out.push(45);
    push2(&mut out, m);
    out.push(45);
    push2(&mut out, d);
    match String::from_utf8(out) {
        Ok(t) => t,
        Err(_) => String::new(),
    }
}

// "YYYY-MM-DDTHH:MM:SSZ" of the moment, V1's now_iso.
pub fn iso_now(n: &Now) -> String
    requires 1970 <= n.year <= 9999, 1 <= n.month <= 12, 1 <= n.day <= 31, 0 <= n.hour <= 23, 0 <= n.minute <= 59,
        0 <= n.second <= 59,
{
    let mut out: Vec<u8> = Vec::new();
    push4(&mut out, n.year);
    out.push(45);
    push2(&mut out, n.month);
    out.push(45);
    push2(&mut out, n.day);
    out.push(84);
    push2(&mut out, n.hour);
    out.push(58);
    push2(&mut out, n.minute);
    out.push(58);
    push2(&mut out, n.second);
    out.push(90);
    match String::from_utf8(out) {
        Ok(t) => t,
        Err(_) => String::new(),
    }
}

pub fn push_text(out: &mut Vec<u8>, t: &String) {
    push_all(out, t.as_bytes());
}

pub fn done(out: Vec<u8>) -> String {
    match String::from_utf8(out) {
        Ok(t) => t,
        Err(_) => String::new(),
    }
}
"#;
