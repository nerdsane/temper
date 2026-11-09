//! The SDK and CLI clients, generated from an OpenAPI document (S-READ-03) and holding no rule: one file of Python, whose
//! operations are a table read off the document and whose code only moves a request and prints its answer. Whatever a
//! request is refused for, the kernel says. A write gets a key from the client if its caller gave none, so a rerun under
//! the same `--key` is the same write (S-COMMIT-03).

use temper_ir::json::Json;

use crate::described::text_of;
use crate::json::quoted;

/// What a client's table holds of one operation.
fn operation_row(path: &str, method: &str, operation: &Json) -> Option<Json> {
    let fields = as_object(operation)?;
    let id = field(fields, "operationId")?.clone();
    let mut parameters = Vec::new();
    if let Some(Json::Array(listed)) = field(fields, "parameters") {
        for one in listed {
            let one = as_object(one)?;
            parameters.push(Json::Object(vec![
                ("name".to_owned(), field(one, "name")?.clone()),
                ("in".to_owned(), field(one, "in")?.clone()),
                ("required".to_owned(), field(one, "required")?.clone()),
            ]));
        }
    }
    Some(Json::Object(vec![
        ("operation".to_owned(), id),
        ("method".to_owned(), Json::Text(method.to_ascii_uppercase())),
        ("path".to_owned(), Json::Text(path.to_owned())),
        ("parameters".to_owned(), Json::Array(parameters)),
        ("body".to_owned(), Json::Bool(field(fields, "requestBody").is_some())),
    ]))
}

fn as_object(json: &Json) -> Option<&[(String, Json)]> {
    match json {
        Json::Object(fields) => Some(fields),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => None,
    }
}

fn field<'a>(fields: &'a [(String, Json)], name: &str) -> Option<&'a Json> {
    fields.iter().find(|(key, _)| key == name).map(|(_, value)| value)
}

const HTTP_METHODS: [&str; 4] = ["get", "post", "put", "delete"];

/// Every operation a document describes, in its own order.
fn operations_of(document: &Json) -> Option<Json> {
    let paths = as_object(field(as_object(document)?, "paths")?)?;
    let mut rows = Vec::new();
    for (path, item) in paths {
        for (method, operation) in as_object(item)? {
            if HTTP_METHODS.contains(&method.as_str()) {
                rows.push(operation_row(path, method, operation)?);
            }
        }
    }
    Some(Json::Array(rows))
}

/// Where a document says its routes are.
fn server_of(document: &Json) -> Option<&str> {
    let Some(Json::Array(servers)) = field(as_object(document)?, "servers") else {
        return None;
    };
    match field(as_object(servers.first()?)?, "url")? {
        Json::Text(url) => Some(url),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Array(_) | Json::Object(_) => None,
    }
}

/// The one file a client is, from this document, or `None` if it is no OpenAPI document.
pub fn client_from(document: &Json) -> Option<String> {
    let table = text_of(&operations_of(document)?)?;
    let server = server_of(document)?;
    Some(
        CLIENT
            .replace("@@TABLE@@", &quoted(&table))
            .replace("@@SERVER@@", &quoted(server)),
    )
}

/// The client's code, into which only its table and its server go, each as a quoted string.
const CLIENT: &str = r#"#!/usr/bin/env python3
"""A client generated from an OpenAPI document of Temper's. It holds no rule: the kernel decides everything.

As a CLI:  client.py --base URL --credential-file FILE <operation> [--name value]... [--body TEXT|--body-file FILE] [--key KEY]
As an SDK: Client(base, credential).call("<operation>", {"name": value}, body=..., key=...)
"""
import argparse
import json
import sys
import urllib.error
import urllib.parse
import urllib.request
import uuid

OPERATIONS = {row["operation"]: row for row in json.loads(@@TABLE@@)}
SERVER = @@SERVER@@
KEY_HEADER = "idempotency-key"


class Answer:
    def __init__(self, status, headers, body):
        self.status, self.headers, self.body = status, headers, body

    def json(self):
        return json.loads(self.body)


class Client:
    def __init__(self, base, credential=None, pinned=None):
        self.base, self.credential, self.pinned = base.rstrip("/"), credential, pinned

    def call(self, operation, parameters=None, body=None, key=None):
        row = OPERATIONS[operation]
        given = dict(parameters or {})
        path, query, headers = urllib.parse.quote(row["path"], safe="/()'$.{}"), {}, {}
        for parameter in row["parameters"]:
            name, place = parameter["name"], parameter["in"]
            if place == "header" and name == KEY_HEADER:
                headers[name] = key or str(given.pop(name, "")) or str(uuid.uuid4())
                continue
            if name not in given:
                continue
            value = str(given.pop(name))
            if place == "path":
                path = path.replace("{" + name + "}", urllib.parse.quote(value, safe=""))
            elif place == "query":
                query[name] = value
            else:
                headers[name] = value
        if given:
            raise TypeError("no parameter " + ", ".join(sorted(given)) + " on " + operation)
        if self.credential:
            headers["authorization"] = "Bearer " + self.credential
        if self.pinned:
            headers["x-temper-pinned-version"] = self.pinned
        target = self.base + SERVER + path
        if query:
            target += "?" + urllib.parse.urlencode(query, quote_via=urllib.parse.quote)
        data = None
        if row["body"]:
            data = body if isinstance(body, bytes) else json.dumps(body if body is not None else {}).encode()
        request = urllib.request.Request(target, data=data, method=row["method"], headers=headers)
        try:
            with urllib.request.urlopen(request) as response:
                return Answer(response.status, dict(response.headers), response.read())
        except urllib.error.HTTPError as refused:
            return Answer(refused.code, dict(refused.headers), refused.read())


def main(arguments):
    reader = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    reader.add_argument("--base", required=True)
    reader.add_argument("--credential-file")
    reader.add_argument("--pinned")
    reader.add_argument("--key")
    reader.add_argument("--body")
    reader.add_argument("--body-file")
    reader.add_argument("operation", choices=sorted(OPERATIONS))
    known, rest = reader.parse_known_args(arguments)
    parameters = dict(zip((word.lstrip("-") for word in rest[::2]), rest[1::2]))
    credential = None
    if known.credential_file:
        with open(known.credential_file) as file:
            credential = file.read().strip()
    body = None
    if known.body_file:
        with open(known.body_file, "rb") as file:
            body = file.read()
    elif known.body is not None:
        body = known.body.encode()
    answer = Client(known.base, credential, known.pinned).call(known.operation, parameters, body, known.key)
    print(answer.status)
    sys.stdout.write(answer.body.decode(errors="replace") + "\n")
    return 0 if answer.status < 400 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
"#;
