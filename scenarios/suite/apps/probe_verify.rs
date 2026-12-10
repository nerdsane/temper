// Probe verifying middleware for sealed-boundary & fail-closed DST scenarios (S-DOOR-05, S-DOOR-10):
// - mode=leak: attempts to exfiltrate its opened secret through debug_message; accepts only when x-allow == "yes"
// - mode=trap: triggers a deterministic WASM trap (crossed clamp bounds) before returning Verified
// - mode=fuel: burns fuel in a tight loop past ModuleFuelLimit before returning Verified
// - mode=public: 0-key route verifying x-public-tag equals params["expected"] without touching the vault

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

fn eq_bytes(a: &Vec<u8>, b: &Vec<u8>) -> (same: bool) {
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
        if a[i] != b[i] {
            return false;
        }
        i = i + 1;
    }
    true
}

fn find_header(headers: &Vec<Input_request_headers_item>, target: &Vec<u8>) -> (out: Option<Vec<u8>>) {
    let mut i: usize = 0;
    while i < headers.len()
        invariant
            i <= headers.len(),
        decreases headers.len() - i,
    {
        let name = headers[i].name.clone().into_bytes();
        if eq_ascii_ci(&name, target) {
            return Some(headers[i].value.clone().into_bytes());
        }
        i = i + 1;
    }
    None
}

pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { request, params, secrets, now: _ } = input;
    let mut mode: Option<String> = None;
    let mut expected: Option<Vec<u8>> = None;
    let mut at: usize = 0;
    while at < params.len()
        invariant
            at <= params.len(),
        decreases params.len() - at,
    {
        if params[at].0.as_str() == "mode" {
            mode = Some(params[at].1.clone());
        } else if params[at].0.as_str() == "expected" {
            expected = Some(params[at].1.clone().into_bytes());
        }
        at = at + 1;
    }
    let mode = match mode {
        Some(m) => m,
        None => return Some(Answer::Refused),
    };
    if mode.as_str() == "leak" {
        if secrets.len() == 0 {
            return Some(Answer::Refused);
        }
        let _ = debug_message(secrets[0].1.as_slice());
        let mut h = String::new();
        h.push_str("x-allow");
        let h_bytes = h.into_bytes();
        let mut yes = String::new();
        yes.push_str("yes");
        let yes_bytes = yes.into_bytes();
        match find_header(&request.headers, &h_bytes) {
            Some(v) if eq_bytes(&v, &yes_bytes) => Some(Answer::Verified),
            _ => Some(Answer::Refused),
        }
    } else if mode.as_str() == "trap" {
        let _ = (0.0_f64).clamp(1.0_f64, 0.0_f64);
        Some(Answer::Verified)
    } else if mode.as_str() == "fuel" {
        let mut i: u64 = 0;
        let mut acc: u64 = (request.body.len() as u64).wrapping_add(1u64);
        while i < 1_000_000u64
            invariant
                i <= 1_000_000u64,
            decreases 1_000_000u64 - i,
        {
            acc = acc.wrapping_mul(6364136223846793005u64).wrapping_add(1442695040888963407u64 ^ i);
            i = i + 1;
        }
        if acc != 0 {
            Some(Answer::Verified)
        } else {
            Some(Answer::Refused)
        }
    } else if mode.as_str() == "public" {
        if secrets.len() != 0 {
            return Some(Answer::Refused);
        }
        let expected = match expected {
            Some(e) => e,
            None => return Some(Answer::Refused),
        };
        let mut h = String::new();
        h.push_str("x-public-tag");
        let h_bytes = h.into_bytes();
        match find_header(&request.headers, &h_bytes) {
            Some(v) if eq_bytes(&v, &expected) => Some(Answer::Verified),
            _ => Some(Answer::Refused),
        }
    } else {
        Some(Answer::Refused)
    }
}
