// One hex digit, lower case.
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

pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { request, params, secrets, now, random } = input;
    let mut header: Option<String> = None;
    let mut prefix = String::new();
    let mut at: usize = 0;
    while at < params.len()
        invariant
            at <= params.len(),
        decreases params.len() - at,
    {
        if params[at].0.as_str() == "header" {
            header = Some(params[at].1.clone());
        } else if params[at].0.as_str() == "prefix" {
            prefix = params[at].1.clone();
        }
        at = at + 1;
    }
    let header = match header {
        Some(header) => header,
        None => return None,
    };
    if secrets.len() != 1 {
        return None;
    }
    let key = match String::from_utf8(secrets[0].1.clone()) {
        Ok(key) => key,
        Err(_) => return None,
    };
    let Input_request { method, path, headers, body } = request;
    let mut sent: Vec<Answer_headers_item> = Vec::new();
    let mut at: usize = 0;
    while at < headers.len()
        invariant
            at <= headers.len(),
        decreases headers.len() - at,
    {
        sent.push(Answer_headers_item { name: headers[at].name.clone(), value: headers[at].value.clone() });
        at = at + 1;
    }
    let mut value = prefix;
    value.push_str(key.as_str());
    sent.push(Answer_headers_item { name: header, value });
    // The time and the random bytes this send was handed, so the far side hears each send signed afresh (S-DOOR-10):
    // the time in decimal milliseconds, the bytes in lower-case hex. The hex is written into room for 5 MiB, more than
    // half the 8 MiB keyed.qnt gives this module, so a second call into the same instance would run out of memory.
    if now < 0 {
        return None;
    }
    let mut left: i64 = now;
    let mut backwards: Vec<u8> = Vec::new();
    while left > 0
        invariant
            left >= 0,
        decreases left,
    {
        backwards.push(b'0' + ((left % 10) as u8));
        left = left / 10;
    }
    if backwards.len() == 0 {
        backwards.push(b'0');
    }
    let mut digits: Vec<u8> = Vec::new();
    let mut at: usize = backwards.len();
    while at > 0
        invariant
            at <= backwards.len(),
        decreases at,
    {
        at = at - 1;
        digits.push(backwards[at]);
    }
    let signed_at = match String::from_utf8(digits) {
        Ok(signed_at) => signed_at,
        Err(_) => return None,
    };
    let mut nonce: Vec<u8> = Vec::with_capacity(5242880);
    let mut at: usize = 0;
    while at < random.len()
        invariant
            at <= random.len(),
        decreases random.len() - at,
    {
        nonce.push(hex_digit(random[at] / 16));
        nonce.push(hex_digit(random[at] % 16));
        at = at + 1;
    }
    let nonce = match String::from_utf8(nonce) {
        Ok(nonce) => nonce,
        Err(_) => return None,
    };
    let mut name = String::new();
    name.push_str("x-signed-at");
    sent.push(Answer_headers_item { name, value: signed_at });
    let mut name = String::new();
    name.push_str("x-nonce");
    sent.push(Answer_headers_item { name, value: nonce });
    Some(Answer { method, path, headers: sent, body })
}
