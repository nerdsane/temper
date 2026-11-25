pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { request, params, secrets, now: _, random: _ } = input;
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
    Some(Answer { method, path, headers: sent, body })
}
