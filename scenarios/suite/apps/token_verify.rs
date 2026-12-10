// Shared-token verifying middleware (S-DOOR-05, S-DOOR-10): compares a configured request header
// against the route's one vault secret in constant time.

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

pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { request, params, secrets, now: _ } = input;
    let mut header_name: Option<Vec<u8>> = None;
    let mut at: usize = 0;
    while at < params.len()
        invariant
            at <= params.len(),
        decreases params.len() - at,
    {
        if params[at].0.as_str() == "header" {
            header_name = Some(params[at].1.clone().into_bytes());
        }
        at = at + 1;
    }
    let target = match header_name {
        Some(name) => name,
        None => return Some(Answer::Refused),
    };
    if secrets.len() != 1 {
        return Some(Answer::Refused);
    }
    let secret = &secrets[0].1;
    let mut found: Option<Vec<u8>> = None;
    let mut i: usize = 0;
    while i < request.headers.len()
        invariant
            i <= request.headers.len(),
        decreases request.headers.len() - i,
    {
        let name_bytes = request.headers[i].name.clone().into_bytes();
        if eq_ascii_ci(&name_bytes, &target) {
            if found.is_some() {
                return Some(Answer::Refused);
            }
            found = Some(request.headers[i].value.clone().into_bytes());
        }
        i = i + 1;
    }
    let presented = match found {
        Some(v) => v,
        None => return Some(Answer::Refused),
    };
    if ct_eq(&presented, secret) {
        Some(Answer::Verified)
    } else {
        Some(Answer::Refused)
    }
}
